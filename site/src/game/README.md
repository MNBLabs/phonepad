# One Bar Left

The game at `/play/`. It exists so that PhonePad can be tried the minute it is
set up, and it reads the controller the way any other game does: through Windows
and the browser's Gamepad API. Nothing in it knows about PhonePad.

- `core/` input, the clock, checkpoints. `sim/` the four stages: rules and
  physics, no drawing. `render/` the pictures. `game.js` the loop and the menus.
- Everything in `core/` and `sim/` runs without a browser. `npm test` plays every
  stage with bots that see the game 100 ms late and turn the phone no faster than
  the hands in our first recorded test.
- A stage's state is plain data. Anything that matters after a rewind has to be in
  it from the start; anything only the picture needs belongs in the view.

## Where everything came from

All of it was made for this game: the code, the lettering, the sprites (which are
text in `render/gfx.js`), the sounds and the tune (which are numbers in
`audio.js`). There are no image, audio or font files, no asset packs, no samples
and no code from tutorials or other games. The one thing not made here is
PhonePad's own mark, from `brand/mark.svg`.

Seeing a road from behind a car, swinging on ropes and shooting drones are old
ideas that belong to nobody. How another game *looks* does belong to somebody, so
keep new art and levels our own. Contributions to this folder should say the same
of what they add.
