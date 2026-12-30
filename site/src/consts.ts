/** Strings that appear in more than one place, so they cannot drift apart. */

export const SITE_NAME = "PhonePad";
export const TAGLINE = "No controller? Use your phone.";
/** Search results show about 160 characters; keep it inside that. */
export const DESCRIPTION =
  "Use your Android phone as a wireless Xbox controller for Windows. Tilt to " +
  "steer, play with two phones. Free, no Bluetooth. For Steam and Xbox Cloud " +
  "Gaming.";

export const REPO = "https://github.com/MNBLabs/phonepad";
export const RELEASES = `${REPO}/releases/latest`;
/** Stable asset names, staged by .github/workflows/release.yml. */
export const DOWNLOAD_APK = `${REPO}/releases/latest/download/PhonePad-arm64.apk`;
export const DOWNLOAD_COMPANION = `${REPO}/releases/latest/download/PhonePad-Companion.exe`;
/** For Windows on ARM (Snapdragon PCs). */
export const DOWNLOAD_COMPANION_ARM = `${REPO}/releases/latest/download/PhonePad-Companion-arm64.exe`;
export const DOWNLOAD_SUMS = `${REPO}/releases/latest/download/SHA256SUMS.txt`;
export const ISSUES = `${REPO}/issues`;

/** The release the site describes. Change with every release, with the
 * "What's new" page, in the same commit. */
export const VERSION = "1.2.0";
export const VERSION_SHORT = "1.2";
export const RELEASE_DATE = "31 December 2026";
export const RELEASE_NOTES = `${REPO}/releases/tag/v${VERSION}`;
export const CHANGELOG = `${REPO}/blob/main/CHANGELOG.md`;
export const DISCUSSIONS = `${REPO}/discussions`;
export const VIGEM = "https://github.com/nefarius/ViGEmBus/releases/tag/v1.22.0";

/**
 * Measured, not claimed. Every number here has a line in docs/benchmarks.md,
 * and nothing goes on this site that the docs do not support.
 */
export const MEASURED = {
  latency: "4.9–8.0 ms",
  rate: "249/sec",
  loss: "0.0%",
  packets: "42,805",
  jitter: "0.1–0.6 ms",
};

/**
 * Filled in from repository variables at build time. Absent means the feature
 * is simply not on — no placeholder ids, no half-configured tags.
 */
export const ADSENSE_CLIENT = import.meta.env.PUBLIC_ADSENSE_CLIENT ?? "";
/** One responsive ad unit, reused on every page that carries a slot. */
export const ADSENSE_SLOT = import.meta.env.PUBLIC_ADSENSE_SLOT ?? "";
export const GA_ID = import.meta.env.PUBLIC_GA_ID ?? "";
export const SPONSORS = import.meta.env.PUBLIC_SPONSORS_URL ?? "";
export const KOFI = import.meta.env.PUBLIC_KOFI_URL ?? "";

/**
 * The data controller as named in the policies: PhonePad is by DynShift, and
 * DynShift is not a registered company (yet). The contact is DynShift's.
 */
export const CONTROLLER = "DynShift";
export const CONTACT = "official@dynshift.com";
export const POLICY_DATE = "31 December 2026";

/** Where the people behind the project are, for the footer. */
export const AUTHOR = "Nishan Bhuinya";
export const AUTHOR_GITHUB = "https://github.com/nishanbhuinya";
export const AUTHOR_INSTAGRAM = "https://www.instagram.com/nishanbhuinya/";
export const DYNSHIFT = "https://dynshift.com";
export const DYNSHIFT_INSTAGRAM = "https://www.instagram.com/dynshift/";
