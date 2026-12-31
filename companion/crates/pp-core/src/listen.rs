//! Waiting for a datagram, for a limited time, without losing any.
//!
//! The obvious way is a receive timeout on the socket. On Windows that is a
//! trap: a receive that times out can take an arriving datagram down with it,
//! and Microsoft's own note on `SO_RCVTIMEO` calls the socket's state
//! afterwards indeterminate. Measured on a busy PC, waiting 15 ms at a time
//! lost something in 24 of 35,000 short exchanges, once for two seconds on
//! end, where waiting any other way lost nothing in 84,000. To a player that
//! was "The PC did not answer", now and then, for no reason anyone could find.
//!
//! So the socket never blocks. The waiting is done by `WSAPoll`, which only
//! looks, and a receive is only asked for once there is something to receive.

use std::io::{self, ErrorKind};
use std::net::{SocketAddr, UdpSocket};
use std::os::windows::io::AsRawSocket;
use std::time::Duration;

use windows_sys::Win32::Networking::WinSock::{
    WSAGetLastError, WSAPoll, POLLRDNORM, SOCKET, SOCKET_ERROR, WSAPOLLFD,
};

pub struct Listener(UdpSocket);

impl Listener {
    pub fn new(sock: UdpSocket) -> io::Result<Self> {
        sock.set_nonblocking(true)?;
        Ok(Self(sock))
    }

    pub fn socket(&self) -> &UdpSocket {
        &self.0
    }

    /// The next datagram, or `None` if none came in time.
    pub fn recv(&self, buf: &mut [u8], wait: Duration) -> io::Result<Option<(usize, SocketAddr)>> {
        // Under load there is usually one waiting already, and asking for it is
        // cheaper than asking whether to ask.
        if let Some(got) = self.take(buf)? {
            return Ok(Some(got));
        }
        let mut fd = WSAPOLLFD {
            fd: self.0.as_raw_socket() as SOCKET,
            events: POLLRDNORM,
            revents: 0,
        };
        let ready = unsafe { WSAPoll(&mut fd, 1, wait.as_millis() as i32) };
        if ready == SOCKET_ERROR {
            return Err(io::Error::from_raw_os_error(unsafe { WSAGetLastError() }));
        }
        if ready == 0 {
            return Ok(None);
        }
        // Also reached for a socket error, which the receive then reports.
        self.take(buf)
    }

    fn take(&self, buf: &mut [u8]) -> io::Result<Option<(usize, SocketAddr)>> {
        match self.0.recv_from(buf) {
            Ok(got) => Ok(Some(got)),
            Err(e) if e.kind() == ErrorKind::WouldBlock => Ok(None),
            Err(e) => Err(e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    fn pair() -> (Listener, UdpSocket, SocketAddr) {
        let sock = UdpSocket::bind("0.0.0.0:0").unwrap();
        let to = SocketAddr::from(([127, 0, 0, 1], sock.local_addr().unwrap().port()));
        (
            Listener::new(sock).unwrap(),
            UdpSocket::bind("127.0.0.1:0").unwrap(),
            to,
        )
    }

    #[test]
    fn it_waits_as_long_as_asked_and_wakes_at_once() {
        let (l, phone, to) = pair();
        let mut buf = [0u8; 64];
        let t = Instant::now();
        assert!(l
            .recv(&mut buf, Duration::from_millis(60))
            .unwrap()
            .is_none());
        assert!(t.elapsed() >= Duration::from_millis(45));

        let waiting = std::thread::spawn(move || {
            let mut buf = [0u8; 64];
            let got = l.recv(&mut buf, Duration::from_secs(5)).unwrap();
            (got.map(|(n, _)| n), Instant::now())
        });
        std::thread::sleep(Duration::from_millis(50));
        let sent = Instant::now();
        phone.send_to(b"hello", to).unwrap();
        let (got, at) = waiting.join().unwrap();
        assert_eq!(got, Some(5));
        assert!(at - sent < Duration::from_millis(500));
    }

    /// Datagrams timed to land just as a wait runs out, which is where the
    /// receive timeout used to lose them.
    #[test]
    fn nothing_that_arrives_as_a_wait_ends_is_lost() {
        let (l, phone, to) = pair();
        const N: u32 = 400;
        let sender = std::thread::spawn(move || {
            for i in 0..N {
                std::thread::sleep(Duration::from_micros(1500 + (i as u64 * 137) % 1000));
                phone.send_to(&i.to_le_bytes(), to).unwrap();
            }
        });
        let mut buf = [0u8; 64];
        let mut seen = 0;
        let quiet = Instant::now() + Duration::from_secs(20);
        while seen < N && Instant::now() < quiet {
            if let Some((4, _)) = l.recv(&mut buf, Duration::from_millis(2)).unwrap() {
                let i = u32::from_le_bytes(buf[..4].try_into().unwrap());
                assert_eq!(i, seen, "in order, with none missing");
                seen += 1;
            }
        }
        sender.join().unwrap();
        assert_eq!(seen, N);
    }

    #[test]
    fn something_too_big_is_an_error_and_not_the_end() {
        let (l, phone, to) = pair();
        let mut buf = [0u8; 16];
        phone.send_to(&[1u8; 200], to).unwrap();
        phone.send_to(b"after", to).unwrap();
        let wait = Duration::from_secs(2);
        assert!(l.recv(&mut buf, wait).is_err());
        assert_eq!(l.recv(&mut buf, wait).unwrap().unwrap().0, 5);
    }
}
