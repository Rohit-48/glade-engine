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


def noise(seed, count, low, high):
    """Noise between two frequencies."""
    pitch = np.fft.rfftfreq(count, 1 / RATE)
    loudness = np.zeros_like(pitch)
    band = (pitch > low / 4) & (pitch < high * 4)
    p = pitch[band]
    loudness[band] = 1 / ((1 + (low / p) ** 4) * (1 + (p / high) ** 4))
    waves = loudness * np.exp(2j * np.pi * np.random.default_rng(seed).random(len(pitch)))
    sound = np.fft.irfft(waves, count)
    return sound / np.abs(sound).max()


def soft(sound, attack=0.004, release=0.04):
    """No click at the start or the end."""
    t = np.arange(len(sound)) / RATE
    return sound * np.minimum(t / attack, 1) * np.minimum((t[-1] - t) / release, 1)


def bells(notes, seconds, fade=0.5):
    """`notes` are (start in seconds, pitch). The overtones of a bell are no whole multiples of its lowest tone."""
    t = times(seconds)
    sound = np.zeros(len(t))
    for start, pitch in notes:
        late = np.maximum(t - start, 0)
        for ratio, level, share in ((1, 1, 1), (2.76, 0.3, 0.45), (5.4, 0.1, 0.2)):
            sound += np.sin(math.tau * pitch * ratio * late) * np.exp(-late / (fade * share)) * level
    return soft(sound, 0.002, 0.2)


def step(seed):
    """A soft sole on a hard floor."""
    t = times(0.16)
    tap = noise(seed, len(t), 500, 1800) * np.exp(-t / 0.016)
    thump = np.sin(math.tau * (110 * t - 120 * t**2)) * np.exp(-t / 0.025)
    return soft(0.4 * tap + 0.7 * thump)


def door():
    """Air, and a panel that stops with a small knock."""
    t = times(0.8)
    air = noise(4, len(t), 500, 2600) * np.sin(np.pi * np.minimum(t / 0.6, 1)) ** 2
    hum = np.sin(math.tau * (90 * t + 40 * t**2)) * np.sin(np.pi * np.minimum(t / 0.6, 1))
    late = np.maximum(t - 0.55, 0)
    knock = np.sin(math.tau * 140 * late) * np.exp(-late / 0.03) * (t > 0.55)
    return soft(0.5 * air + 0.25 * hum + 0.6 * knock)


def lift():
    """A motor that starts, pulls and stops. As long as a ride in `shop.ron`."""
    t = times(4.5)
    effort = np.clip(np.minimum(t / 0.7, (4.5 - t) / 0.7), 0, 1)
    turn = np.cumsum(38 + 24 * effort) / RATE
    motor = sum(np.sin(math.tau * k * turn) / k for k in (1, 2, 3, 5))
    rope = noise(9, len(t), 300, 1400) * (0.6 + 0.4 * np.sin(math.tau * 6 * t))
    return soft((0.5 * motor + 0.25 * rope) * effort**2, 0.05, 0.1)


def water():
    """A thin stream: noise, and drops that rise in pitch."""
    t = times(1.5)
    stream = noise(5, len(t), 900, 4500) * 0.35
    rng = np.random.default_rng(6)
    for start in np.sort(rng.uniform(0.05, 1.3, 42)):
        late = np.maximum(t - start, 0)
        pitch = rng.uniform(500, 1500)
        stream += np.sin(math.tau * pitch * (late + 3 * late**2)) * np.exp(-late / 0.02) * (t > start) * rng.uniform(0.1, 0.4)
    return soft(stream, 0.15, 0.35)


def endless(sound, overlap):
    """Fades the last part into the first one, so that a loop has no seam."""
    count = int(RATE * overlap)
    fade = np.sin(np.linspace(0, np.pi / 2, count))
    start = sound[:count] * fade + sound[-count:] * fade[::-1]
    return np.concatenate([start, sound[count:-count]])


def rain():
    """A soft hiss, and many single drops on wood and leaves."""
    t = times(13)
    sound = noise(21, len(t), 700, 5000) * 0.22 + noise(22, len(t), 150, 700) * 0.12
    rng = np.random.default_rng(23)
    short = times(0.05)
    for start in rng.uniform(0, 12.9, 1500):
        at = int(start * RATE)
        drop = np.sin(math.tau * rng.uniform(700, 2600) * short) * np.exp(-short / rng.uniform(0.002, 0.008))
        sound[at:at + len(short)] += drop[:len(sound) - at] * rng.uniform(0.02, 0.2) ** 1.3
    return endless(sound, 1)


def wind():
    """Air that swells and falls, with a faint whistle on top."""
    t = times(26)
    swell = 0.55 + 0.25 * np.sin(math.tau * t / 25 * 3) + 0.2 * np.sin(math.tau * t / 25 * 7 + 1)
    low, high = noise(24, len(t), 90, 420), noise(25, len(t), 500, 900)
    return endless(low * swell + 0.25 * high * swell ** 3, 1)


def soil():
    """Three crumbly handfuls."""
    t = times(0.6)
    sound = np.zeros(len(t))
    for seed, start in ((7, 0.0), (8, 0.13), (9, 0.24)):
        late = np.maximum(t - start, 0)
        sound += noise(seed, len(t), 300, 2200) * np.exp(-late / 0.07) * (t >= start)
    grain = np.random.default_rng(10).random(len(t)) < 0.004
    return soft(sound * 0.7 + np.convolve(grain, np.exp(-np.arange(200) / 40), "same") * 0.25 * np.exp(-t / 0.25))


def seed():
    """Rattles in its bag."""
    t = times(0.4)
    sound = np.zeros(len(t))
    for n, start in enumerate((0.0, 0.07, 0.12, 0.2)):
        late = np.maximum(t - start, 0)
        sound += noise(11 + n, len(t), 2500, 6000) * np.exp(-late / 0.018) * (t >= start)
    return soft(sound)


def pot():
    """Clay on wood."""
    t = times(0.35)
    clay = sum(np.sin(math.tau * pitch * t) * np.exp(-t / fade) * level
               for pitch, fade, level in ((410, 0.05, 1), (985, 0.03, 0.5), (1730, 0.02, 0.25)))
    wood = np.sin(math.tau * 130 * t) * np.exp(-t / 0.05)
    return soft(0.6 * clay + 0.7 * wood, 0.001)


def coins():
    rng = np.random.default_rng(15)
    return bells([(at, pitch * rng.uniform(0.98, 1.02)) for at, pitch in
                  ((0, 2100), (0.06, 2650), (0.13, 2350), (0.21, 3150))], 0.8, 0.12)


def refuse():
    """Two low, short notes that go down."""
    t = times(0.5)
    sound = np.zeros(len(t))
    for start, pitch in ((0, 196), (0.17, 155.6)):
        late = np.maximum(t - start, 0)
        tone = np.sin(math.tau * pitch * late) + 0.4 * np.sin(math.tau * 2 * pitch * late) + 0.15 * np.sin(math.tau * 3 * pitch * late)
        sound += tone * np.exp(-late / 0.09) * (t >= start)
    return soft(sound)


def music():
    """Slow plucked chords over a soft pad. Everything wraps round the end, so the loop has no seam."""
    beat, chords = 0.5, ((130.81, 164.81, 196.0, 246.94), (110.0, 130.81, 164.81, 196.0),
                         (87.31, 130.81, 174.61, 220.0), (98.0, 146.83, 196.0, 220.0))
    order = (0, 2, 1, 3, 2, 1, 3, 2)
    bar = beat * len(order)
    seconds = bar * len(chords) * 2
    t = times(seconds)
    sound = np.zeros(len(t))
    rng = np.random.default_rng(16)
    pluck_time = times(3)
    for index in range(len(chords) * 2):
        chord = chords[index % len(chords)]
        away = np.abs((t - (index + 0.5) * bar + seconds / 2) % seconds - seconds / 2)
        swell = np.cos(np.clip(away / bar, 0, 1) * np.pi / 2) ** 2
        for pitch in chord:
            pitch = round(pitch * seconds) / seconds
            sound += np.sin(math.tau * pitch * t) * swell * 0.09
        for number, voice in enumerate(order):
            # Now and then a note is left out, so that it doesn't sound like a machine.
            if number and rng.random() < 0.25:
                continue
            pitch = chord[voice] * (4 if rng.random() < 0.2 else 2)
            note = sum(np.sin(math.tau * pitch * n * pluck_time) * np.exp(-pluck_time * n / 0.5) / n**1.7 for n in (1, 2, 3, 4))
            at = (int((index * bar + number * beat + rng.uniform(0, 0.02)) * RATE) + np.arange(len(note))) % len(t)
            sound[at] += soft(note, 0.006, 0.2) * rng.uniform(0.2, 0.32)
    return sound


def write(name, make, peak):
    path = AUDIO / f"{name}.wav"
    if path.exists():
        print("kept ", path.name)
        return
    sound = make()
    sound = sound / np.abs(sound).max() * peak
    with wave.open(str(path), "wb") as file:
        file.setnchannels(1)
        file.setsampwidth(2)
        file.setframerate(RATE)
        file.writeframes((sound * 32767).astype("<i2").tobytes())
    print("wrote", path.name)


AUDIO.mkdir(parents=True, exist_ok=True)
write("music", music, 0.5)
for number in (1, 2, 3):
    write(f"step_{number}", lambda: step(number), 0.6)
for name, make in (("door", door), ("lift", lift), ("water", water), ("soil", soil), ("seed", seed), ("pot", pot), ("coins", coins), ("refuse", refuse)):
    write(name, make, 0.7)
write("welcome", lambda: bells(((0, 1318.5), (0.14, 1046.5)), 1.2, 0.35), 0.5)
write("evening", lambda: bells(((0, 523.25), (0.25, 440), (0.5, 392)), 2.2), 0.6)
write("win", lambda: bells(((0, 523.25), (0.13, 659.26), (0.26, 783.99), (0.42, 1046.5), (0.42, 1318.5)), 2.6, 0.8), 0.7)
write("rain", rain, 0.6)
write("wind", wind, 0.6)
