# Voice orb

A round, animated picture of a voice that swells with how loud it is, after ui-components'
`VoiceOrb` (UIC-VOICE-ORB) and its reference stylesheet. The host measures the sound; the orb
opens no microphone.

## RC-VOICE-ORB-1 The orb

- **1.1** `VoiceOrb` is an image named by its label, in a square of 40, 80 or 144 px
  (`VoiceOrbSize::Sm`, `Md`, the default, and `Lg`, after `--ref-voice-orb-size`). It is idle,
  silent and swirls unless `state`, `level` and `pattern` say otherwise (UIC-VOICE-ORB-1.1).
- **1.2** The level runs from 0 to 1 and is held to that range; a bad number is silence. Under
  reduced motion it shows only silence or a steady middle, 0.5, above 0.05 (UIC-VOICE-ORB-1.2). A
  new level eases over `--ref-duration-fast`.

## RC-VOICE-ORB-2 Drawing

- **2.1** It draws a disc of three colors, a soft shape of each over it, and a highlight that only lightens the disc; the
  ripple pattern adds two rings (UIC-VOICE-ORB-2.1). The colors are the theme's category 0, 5 and 2 fills
  (blue, teal and violet) unless `colors` gives three, the first the disc's ground. An idle orb is
  paler.
- **2.2** The disc and its shapes swell with the level, and a glow round the disc reaches further
  the louder the voice. `Swirl` circles the shapes round their places, `Breathe` swells the disc,
  `Ripple` draws a smaller disc and sends rings out further the louder the voice, and `Wave`
  stretches the disc one way and then the other. `Idle` is slowest, then `Listening`, `Speaking`
  and `Thinking`, with the periods of the reference stylesheet (6, 4, 2.5 and 1.6 s). Everything it
  draws stays inside its square. Under reduced motion nothing moves by itself and no ring shows
  (UIC-VOICE-ORB-2.2).

## RC-VOICE-ORB-3 Reading a level

- **3.1** `measure_level` turns samples from -1 to 1 into a level: their root mean square, 0
  below `AudioLevelOptions::floor` (0.02), multiplied by `gain` (3) and held to 1. No samples, or a
  bad sample, are silence (UIC-VOICE-ORB-3.1).
- **3.2** `AudioLevel::follow` takes the level heard each frame and returns the one to show: it
  rises at once, falls a fifth of the way each frame, and settles on the level heard once within
  0.01 of it (UIC-VOICE-ORB-3.2).
