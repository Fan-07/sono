# How the hiding works

The message gets chopped into bits, and each bit becomes a pair of tones: the top one ringing means 1, the bottom one means 0. Sixty-two tones play at once in a narrow band (15–19 kHz by default), about 21 rows of bits a second, after Sono first scoops the music out of that band so the two don't fight. Error correction (Reed-Solomon) fixes bits that get smudged, and the whole thing is written up to 4 times across the song in case part of it gets cut.

With a passphrase it's encrypted first (XChaCha20-Poly1305, key stretched with Argon2id), so even someone who finds the tones just gets noise. Without one, anyone with Sono can read it. That's fine for fun, but not for real secrets. You can also *draw* visible text or a small picture into the spectrogram (`--ink "hi"`, or "Draw in the graph" in the app). That part isn't hidden at all, it's more of a signature.

| knob | options | what it changes |
|---|---|---|
| strength | subtle / **balanced** / strong | louder tones survive rougher handling but are easier to hear |
| band | **high** 15–19k / mid 10–14k / low 5–9k | lower survives worse MP3s, but you start hearing it |
| lock | off / passphrase | encryption. forget the passphrase and it's gone, nobody can recover it |

| survives | doesn't |
|---|---|
| WAV, FLAC, 320k MP3 (tested) | low-bitrate MP3s on the high band (try mid or low) |
| volume changes, a bit of noise, trimming the ends | phone calls, speakers into a mic, most social media re-encoding |
| resampling to a different sample rate | pitch shifting or speeding the song up |

Roughly 4 KB fits per minute of music, so texts are easy, files need to be small. Output is always WAV because re-compressing is exactly what smudges the tones.
