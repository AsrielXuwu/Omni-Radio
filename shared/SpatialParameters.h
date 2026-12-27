#pragma once
// SPDX-License-Identifier: GPL-3.0-or-later
namespace spotify_radio {
struct SpatialParameters {
    // Fixed unity-style gain (targetRms = 0 disables the tune-in loudness spike/drop).
    // Scaled to match the previous steady-state level after disabling RMS normalization.
    float interior = 0.38f, exterior = 0.32f, range = 35.0f, cutoff = 2300.0f;
    float radioVolume = 1.0f, dialogue = 0.48f, cinematic = 0.35f;
    float targetRms = 0.0f, fadeMs = 170.0f;
    float minNormalizationGain = 0.55f;
};
}
