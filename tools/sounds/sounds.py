"""Computes the placeholder sounds of the game and writes them as WAV files.

Needs NumPy only. Every run with the same NumPy version produces the same files.

    pip install numpy
    python3 tools/sounds/sounds.py
"""

import wave
import zlib
from pathlib import Path

import numpy as np

ROOT = Path(__file__).resolve().parents[2]
OUTPUT = ROOT / "assets/sounds"

RATE_HZ = 44_100
# All sounds are equally loud at their peak. The game decides how loud each one plays.
PEAK = 0.9
FADE_OUT_SECONDS = 0.01


def times(seconds):
    return np.arange(round(seconds * RATE_HZ)) / RATE_HZ


def decay(seconds, fall_seconds):
    """Envelope that falls to 37 % in every `fall_seconds`."""
    return np.exp(-times(seconds) / fall_seconds)


def noise(random, seconds, low_hz, high_hz):
    """Noise between two frequencies, with soft edges so that it does not ring."""
    samples = random.standard_normal(round(seconds * RATE_HZ))
    frequencies = np.fft.rfftfreq(samples.size, 1 / RATE_HZ)
    low_cut = 1 / (1 + (low_hz / np.maximum(frequencies, 1)) ** 4)
    high_cut = 1 / (1 + (frequencies / high_hz) ** 4)
    band = np.fft.irfft(np.fft.rfft(samples) * low_cut * high_cut, samples.size)
    return band / np.abs(band).max()


def sweep_phase(seconds, start_hz, end_hz, fall_seconds):
    """Phase of a tone that falls from one frequency towards another, in radians."""
    frequencies = end_hz + (start_hz - end_hz) * decay(seconds, fall_seconds)
    return 2 * np.pi * np.cumsum(frequencies) / RATE_HZ


def saturated(samples, drive):
    """Overdrive. The overtones keep deep sounds audible on small speakers."""
    return np.tanh(samples * drive)


def mixed(seconds, parts):
    """Adds sounds that start at different times. `parts` holds pairs of start in seconds and samples."""
    result = np.zeros(round(seconds * RATE_HZ))
    for start_seconds, samples in parts:
        start = round(start_seconds * RATE_HZ)
        end = min(start + samples.size, result.size)
        result[start:end] += samples[: end - start]
    return result


def gunshot(random, seconds, low_hz, fall_seconds):
    """A crack, the bang behind it and a short thump."""
    crack = noise(random, seconds, 1_500, 10_000) * decay(seconds, 0.008)
    bang = noise(random, seconds, low_hz, 2_200) * decay(seconds, fall_seconds)
    thump = np.sin(sweep_phase(seconds, 220, 70, 0.02)) * decay(seconds, 0.035)
    return saturated(1.5 * crack + 2 * bang + 0.3 * thump, 1.8)


def rifle(random):
    echo = 0.15 * noise(random, 0.4, 300, 1_500) * decay(0.4, 0.1)
    return mixed(0.45, [(0, gunshot(random, 0.3, 250, 0.045)), (0.05, echo)])


def machine_gun(random):
    """A burst of three rounds. The Spitzmaus fires every 0.3 s, so bursts join into steady fire."""
    return mixed(0.3, [(start, gunshot(random, 0.12, 400, 0.02)) for start in (0, 0.09, 0.18)])


def rocket(random):
    seconds = 1.0
    ignition = noise(random, seconds, 200, 3_000) * decay(seconds, 0.03)
    start = 1 - decay(seconds, 0.04)
    hiss = noise(random, seconds, 1_200, 7_000) * decay(seconds, 0.16)
    roar = noise(random, seconds, 150, 1_100) * decay(seconds, 0.3)
    return saturated(ignition + start * (0.8 * hiss + 1.2 * roar), 1.4)


def laser(random):
    seconds = 0.5
    phase = sweep_phase(seconds, 2_600, 180, 0.09)
    # Two tones slightly out of tune beat against each other.
    tone = saturated(np.sin(phase) + np.sin(1.012 * phase), 1.5)
    sizzle = noise(random, seconds, 3_000, 9_000) * decay(seconds, 0.03)
    return tone * decay(seconds, 0.13) + 0.5 * sizzle


def explosion(random):
    seconds = 1.6
    crack = noise(random, seconds, 800, 8_000) * decay(seconds, 0.03)
    blast = noise(random, seconds, 120, 1_400) * decay(seconds, 0.16)
    rumble = noise(random, seconds, 35, 260) * decay(seconds, 0.45)
    thump = np.sin(sweep_phase(seconds, 130, 38, 0.08)) * decay(seconds, 0.22)
    return saturated(crack + 2.5 * blast + rumble + 0.5 * thump, 1.8)


def collapse(random):
    """Rumble with falling rubble. The game adds the explosions."""
    seconds = 2.2
    swell = (1 - decay(seconds, 0.15)) * decay(seconds, 0.7)
    rumble = 1.5 * noise(random, seconds, 40, 350) * swell
    parts = [(0, rumble)]
    for start in np.sort(random.uniform(0.05, 1.5, 28)):
        low_hz = random.uniform(150, 900)
        stone = noise(random, 0.15, low_hz, 4 * low_hz) * decay(0.15, 0.025)
        parts.append((start, random.uniform(0.2, 0.6) * stone))
    return saturated(mixed(seconds, parts), 1.5)


def static(random):
    """Television noise that flickers and ends like a tube that is switched off."""
    seconds = 0.8
    hiss = noise(random, seconds, 900, 9_000)
    steps = random.uniform(0.35, 1, round(seconds * 50))
    flicker = np.repeat(steps, RATE_HZ // 50)
    fall = np.clip((0.55 - times(seconds)) / 0.1, 0, 1)
    switch_off = np.sin(sweep_phase(0.25, 1_800, 90, 0.05)) * decay(0.25, 0.07)
    return mixed(seconds, [(0, hiss * flicker * fall), (0.5, 0.5 * switch_off)])


def click(random):
    """A switch: the contact closes, and the lever hits its stop."""
    contact = noise(random, 0.03, 2_000, 8_000) * decay(0.03, 0.002)
    stop = np.sin(2 * np.pi * 420 * times(0.05)) * decay(0.05, 0.009)
    return mixed(0.08, [(0, 0.7 * contact), (0.018, stop), (0.018, 0.4 * contact)])


SOUNDS = [rifle, machine_gun, rocket, laser, explosion, collapse, static, click]


def finished(samples):
    """Same peak for all sounds, and a silent end so that the speaker does not crack."""
    fade = np.clip((times(samples.size / RATE_HZ)[::-1]) / FADE_OUT_SECONDS, 0, 1)
    samples = samples * fade
    return samples / np.abs(samples).max() * PEAK


def write_wav(path, samples):
    with wave.open(str(path), "wb") as file:
        file.setnchannels(1)
        file.setsampwidth(2)
        file.setframerate(RATE_HZ)
        file.writeframes(np.round(samples * 32_767).astype("<i2").tobytes())


def main():
    OUTPUT.mkdir(parents=True, exist_ok=True)
    for sound in SOUNDS:
        # A seed of its own keeps every sound the same when another one changes.
        random = np.random.default_rng(zlib.crc32(sound.__name__.encode()))
        write_wav(OUTPUT / f"{sound.__name__}.wav", finished(sound(random)))


if __name__ == "__main__":
    main()
