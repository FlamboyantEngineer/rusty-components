# Voice orb

A flat, round, animated picture of a voice: a disc of drifting clouds that draws in while the
reader speaks and swells while the assistant speaks, after ui-components'
`VoiceOrb` (UIC-VOICE-ORB) and its reference stylesheet. The host measures the sound; the orb
opens no microphone.

## RC-VOICE-ORB-1 The orb

- **1.1** `VoiceOrb` is an image named by its label, in a square of 40, 80 or 144 px
  (`VoiceOrbSize::Sm`, `Md`, the default, and `Lg`, after `--ref-voice-orb-size`). It is idle,
  silent and swirls unless `state`, `level` and `pattern` say otherwise (UIC-VOICE-ORB-1.1).
- **1.2** The level runs from 0 to 1 and is held to that range; a bad number is silence. Under
  reduced motion it shows only silence or a steady middle, 0.5, above 0.05 (UIC-VOICE-ORB-1.2). A
  new level eases over `--ref-duration-fast`. The disc rests at 88% of the square; while
  `Listening` (the reader speaks) it draws in by a tenth of the square times the level, and while
  `Speaking` (the assistant speaks) it swells by as much. `Idle` and `Thinking` keep it at rest
  (UIC-VOICE-ORB-2.2).

## RC-VOICE-ORB-2 Drawing

- **2.1** It draws a flat disc, with no shading: a gradient from the second color at the top to
  the first from three quarters down, a pool of the third at the bottom, two layers of white
  cloud thickest at the top, and a faint streak of light; the clouds and the streak only lighten
  the disc. The ripple pattern adds two rings (UIC-VOICE-ORB-2.1). The colors are the theme's
  category 0, 5 and 2 fills (blue, teal and violet) unless `colors` gives three. A translucent color
  keeps its hue and paints that part of the disc translucent. An idle orb is
  paler.
- **2.2** The clouds are a fractal noise that drifts across the disc and back, the second layer
  the other way and slower; `Swirl` drifts them faster and down as well. `Breathe` swells the disc
  a little, `Ripple` draws a smaller disc (72%) and sends rings out further the louder the voice,
  and `Wave` stretches the disc one way and then the other. `Idle` is slowest, then `Listening`,
  `Speaking` and `Thinking`, with the periods of the reference stylesheet (6, 4, 2.5 and 1.6 s).
  Everything it draws stays inside its square. Under reduced motion nothing moves by itself and
  no ring shows (UIC-VOICE-ORB-2.2).

## RC-VOICE-ORB-3 Reading a level

- **3.1** `measure_level` turns samples from -1 to 1 into a level: their root mean square, 0
  below `AudioLevelOptions::floor` (0.02), multiplied by `gain` (3) and held to 0 to 1. No
  samples, a bad sample, or a gain that gives no finite number, are silence (UIC-VOICE-ORB-3.1).
- **3.2** `AudioLevel` is the envelope of a loudness: `follow(seconds, loudness)` returns its
  mean over the last half second (`with_window` sets another), counting the time before the first
  reading as silence, so a held sound takes the window to reach its level and to fall silent. A
  bad loudness is silence (UIC-VOICE-ORB-3.2). A reading counts for at most a fifth of the window
  before it, so a gap in the readings counts as silence, and a time earlier than the last (a clock
  that starts again) starts the envelope again from silence.
