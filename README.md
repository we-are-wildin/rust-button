<h1 align="left">
  <img src="icon.ico" width="40" alt="" align="top">
  Rust Button
</h1>

**A button. The color of rust. Written in Rust.**
The naming committee met for four seconds and nobody objected.

<p align="left">
  <img src="https://img.shields.io/badge/claude-%23D97757.svg?style=for-the-badge&logo=claude&logoColor=white" alt="Claude" />
  <img src="https://img.shields.io/badge/rust-%23000000.svg?style=for-the-badge&logo=rust&logoColor=white" alt="Rust" />
  <img src="https://img.shields.io/badge/Fuck%20it-Ship%20it-blue?style=for-the-badge" alt="Fuck it">
   <img src="https://img.shields.io/badge/LICENSE-THE%20UNLICENSE-red?style=for-the-badge" alt="LICENSE">
</p>

---

## What it does

1. You double-click `RustButton.exe`.
2. A window appears with one button in it. The button is the color of rust. It says
   "Rust". You have now seen the entire user interface.
3. You click it. Gently. The button goes down. The button comes back up. Nothing else
   happens. This is the correct way to use it.
4. You click it **8 times in 2 seconds** because you are a monster.
   - The button starts to shake.
   - It overheats from rust-brown toward angry orange.
   - Cracks appear. Several cracks. They are not decorative.
   - Then it explodes: screen flash, screen shake, shrapnel everywhere, and a very loud
     boom.
5. The window says "you broke it." for a couple of seconds, then "rebuilding...", then a
   brand-new button appears as if nothing ever happened. Your conscience is not so lucky.

Space and Enter press the button too, if you'd like to destroy it with your keyboard.

## Features

- One button
- Rust-colored, with realistic speckles of... rust
- Gets visibly stressed when you mash it, like a coworker on Monday
- Explosion sound baked right into the exe. Nothing to install, nothing to lose
- Rebuilds itself after exploding (the app, not your self-esteem)
- About 470 KB, nearly all of it explosion

## Non-features

- Click counter
- Settings
- High scores
- Achievements ("Congratulations, you have destroyed a button")
- An "Are you sure you want to explode?" dialog
- Mercy

## Running it

Double-click `RustButton.exe`. No installer, no runtime. It only uses DLLs Windows
already ships with.

Windows SmartScreen may get dramatic because the exe isn't code-signed. Click
**More info → Run anyway**, or build it yourself and trust nobody.

## Building it yourself

1. Install Rust from <https://rustup.rs>
2. In this folder:

   ```
   cargo build --release
   ```

3. Your button is at `target/release/RustButton.exe`.

## Tuning how fragile it is

Open `src/main.rs`. The very top has:

```rust
const SPAM_CLICKS: usize = 8;      // this many clicks...
const SPAM_WINDOW_MS: u64 = 2000;  // ...inside this many milliseconds = boom
```

Set it to `3` and `500` for a button with a glass jaw. Set it to `100` and `2000` for a
button that has seen things.

## Swapping the explosion

The sound lives in `assets/boom.wav` and is baked into the exe at build time. It has to
be a plain PCM WAV. The original `boom.mp3` is in there too, and this converts one to
the other:

```
ffmpeg -i boom.mp3 -map_metadata -1 -acodec pcm_s16le assets/boom.wav
```

## How it works

One file, `src/main.rs`. No GUI framework and no 400 dependencies, just `windows-sys`
talking to Windows. The window is double-buffered GDI: the button, the speckles, the
cracks and the shrapnel are all drawn by hand. The click detector keeps the timestamps
of your last 8 clicks, and if the oldest one is under 2 seconds old, you've done it.

## FAQ

**Why does it rebuild itself?**
So you can do it again. We both know you will.

**Can I disarm it?**
No.

**Can I click it slowly forever?**
Yes. It's very patient. It will never explode unless you make it.

**Why is the button label "Rust"?**
Because it's a rust-colored button, written in Rust, and we ran out of ideas at exactly
the right moment.

## License

The code is under the [Unlicense](LICENSE): take it, fork it, sell it, turn it into
something terrible.

The Unlicense covers the code only. `boom.mp3` / `boom.wav` is the explosion sound this
was built around, so if you redistribute it, make sure you're allowed to.
