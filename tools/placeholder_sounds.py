"""Synthesises placeholder sounds into assets/audio.

    python3 tools/placeholder_sounds.py

Never overwrites a file, so sounds you made yourself are safe. Delete one to get the placeholder
back. Needs numpy.
"""
import math
import wave
from pathlib import Path

import numpy as np

RATE = 44100
AUDIO = Path(__file__).resolve().parent.parent / "assets" / "audio"


def times(seconds):
    return np.arange(int(RATE * seconds)) / RATE


def noise(rng, count, low, high, slope):
    """Noise between two frequencies. It repeats without a seam, because it is built from waves that
    all fit a whole number of times. `slope` is how quickly high tones get weaker."""
    pitch = np.fft.rfftfreq(count, 1 / RATE)
    loudness = np.zeros_like(pitch)
    band = (pitch > low / 4) & (pitch < high * 4)
    p = pitch[band]
    loudness[band] = p**-slope / ((1 + (low / p) ** 4) * (1 + (p / high) ** 4))
    waves = loudness * np.exp(2j * np.pi * rng.random(len(pitch)))
    sound = np.fft.irfft(waves, count)
    return sound / np.abs(sound).max()


def chirp(rng, base):
    """One short bird call: a few quick notes that slide in pitch."""
    notes = []
    for _ in range(rng.integers(2, 5)):
        t = times(rng.uniform(0.06, 0.13))
        end = t[-1]
        pitch = base * rng.uniform(0.9, 1.15) * (1 + rng.uniform(-0.18, 0.18) * t / end)
        notes.append(np.sin(math.tau * np.cumsum(pitch) / RATE) * np.sin(np.pi * t / end) ** 2)
        notes.append(np.zeros(int(RATE * rng.uniform(0.03, 0.09))))
    return np.concatenate(notes)


def ambience():
    rng = np.random.default_rng(1)
    seconds = 20
    t = times(seconds)
    sides = []
    for shift in (0.0, 1.1):
        # Gusts also have to fit the loop a whole number of times.
        gust = 0.6 + 0.25 * np.sin(math.tau * 2 * t / seconds + shift) \
            + 0.15 * np.sin(math.tau * 5 * t / seconds + 2 * shift)
        wind = noise(rng, len(t), 90, 500, 0.9) * gust
        leaves = noise(rng, len(t), 1800, 5000, 0.4) * gust**2 * 0.16
        sides.append(wind * 0.5 + leaves)
    sound = np.stack(sides, axis=1)
    for start, base, pan, level in ((1.7, 3100, 0.2, 0.05), (6.2, 2500, 0.8, 0.035),
                                    (7.4, 2550, 0.8, 0.03), (12.6, 3600, 0.6, 0.03),
                                    (16.9, 3000, 0.3, 0.045)):
        call = chirp(rng, base)
        at = (int(start * RATE) + np.arange(len(call))) % len(t)
        sound[at, 0] += call * level * (1 - pan)
        sound[at, 1] += call * level * pan
    return sound


def footstep(seed):
    rng = np.random.default_rng(seed)
    t = times(0.22)
    rustle = noise(rng, len(t), 700, 2600, 0.5) * np.exp(-t / 0.035)
    crackle = noise(rng, len(t), 2500, 6000, 0.2) * np.exp(-np.abs(t - 0.05) / 0.018)
    thump = np.sin(math.tau * (85 * t - 60 * t**2)) * np.exp(-t / 0.03)
    sound = 0.5 * rustle + 0.2 * crackle + 0.6 * thump
    return sound * np.minimum(t / 0.004, 1) * np.minimum((t[-1] - t) / 0.03, 1)


def chime(notes, gap, seconds):
    """Glass bells: the overtones of a bell are not whole multiples of its lowest tone."""
    t = times(seconds)
    sound = np.zeros((len(t), 2))
    for index, pitch in enumerate(notes):
        late = np.maximum(t - index * gap, 0)
        for ratio, level, fade in ((1, 1, 0.9), (2.76, 0.35, 0.4), (5.4, 0.12, 0.18)):
            tone = np.sin(math.tau * pitch * ratio * late) * np.exp(-late / fade) * level
            pan = 0.5 + 0.15 * (-1) ** index
            sound[:, 0] += tone * (1 - pan)
            sound[:, 1] += tone * pan
    return sound * np.minimum((t[-1] - t) / 0.3, 1)[:, None]


def music():
    """Slow soft chords. Every tone fits the loop a whole number of times, so it has no seam."""
    bar = 8
    chords = ((130.81, 196.0, 329.63, 493.88), (110.0, 196.0, 261.63, 329.63),
              (87.31, 174.61, 261.63, 440.0), (98.0, 196.0, 293.66, 440.0))
    seconds = bar * len(chords)
    t = times(seconds)
    sound = np.zeros((len(t), 2))
    for index, chord in enumerate(chords):
        # Seconds from the middle of this chord, going round the end of the loop.
        away = np.abs((t - (index + 0.5) * bar + seconds / 2) % seconds - seconds / 2)
        swell = np.cos(np.clip(away / bar, 0, 1) * np.pi / 2) ** 2
        for voice, pitch in enumerate(chord):
            pitch = round(pitch * seconds) / seconds
            for side, detune in ((0, -1), (1, 1)):
                # A slightly different pitch in each ear makes it wide.
                own = pitch + detune / seconds
                tone = np.sin(math.tau * own * t) + 0.25 * np.sin(math.tau * 2 * own * t)
                sound[:, side] += tone * swell / (1 + voice * 0.5)
    return sound


def write(name, make, peak):
    path = AUDIO / f"{name}.wav"
    if path.exists():
        print("kept ", path.name)
        return
    sound = make()
    sound = sound / np.abs(sound).max() * peak
    channels = 1 if sound.ndim == 1 else 2
    with wave.open(str(path), "wb") as file:
        file.setnchannels(channels)
        file.setsampwidth(2)
        file.setframerate(RATE)
        file.writeframes((sound * 32767).astype("<i2").tobytes())
    print("wrote", path.name)


AUDIO.mkdir(parents=True, exist_ok=True)
write("music", music, 0.5)
write("ambience", ambience, 0.5)
for number in (1, 2, 3):
    write(f"footstep_{number}", lambda: footstep(number), 0.7)
write("lantern_wake", lambda: chime((523.25, 659.26, 783.99, 1046.5), 0.16, 3.2), 0.7)
write("lantern_sleep", lambda: chime((783.99, 659.26, 523.25), 0.2, 2.6), 0.6)
