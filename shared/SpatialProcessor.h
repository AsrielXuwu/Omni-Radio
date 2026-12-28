#pragma once
#include "SpatialMix.h"
#include "SpatialParameters.h"
#include <cstdint>

namespace spotify_radio {
class SpatialProcessor {
public:
    explicit SpatialProcessor(SpatialParameters config, float rate = 44100.0f) : settings(config),
        sampleRate(std::isfinite(rate) && rate >= 8000 && rate <= 384000 ? rate : 44100.0f),
        lowPass(1.0f - std::exp(-6.2831853f * std::min(settings.cutoff, sampleRate * 0.49f) / sampleRate)) {}

    void setRadioVolume(float volume) { settings.radioVolume = std::clamp(volume, 0.0f, 2.0f); }

    bool render(const short* input, short* output, unsigned frames, StereoGain gain, int32_t mode) {
        return renderImpl(input, frames, gain, mode, [&](unsigned i, float l, float r) {
            output[2 * i] = pcm(l);
            output[2 * i + 1] = pcm(r);
        });
    }

    bool renderFloat(const short* input, float* output, unsigned frames, StereoGain gain, int32_t mode) {
        return renderImpl(input, frames, gain, mode, [&](unsigned i, float l, float r) {
            output[2 * i] = std::clamp(l, -0.98f, 0.98f);
            output[2 * i + 1] = std::clamp(r, -0.98f, 0.98f);
        });
    }

private:
    template <typename Emit>
    bool renderImpl(const short* input, unsigned frames, StereoGain gain, int32_t mode, Emit&& emit) {
        if (!frames) return false;
        const float volume = ((mode & 1) ? settings.interior : settings.exterior) * settings.radioVolume;
        const float duck = (mode & 4) ? settings.cinematic : ((mode & 2) ? settings.dialogue : 1.0f);
        gain = {gain.left * volume * duck, gain.right * volume * duck};
        if (quiet(gain) && quiet(previous)) {
            filtered = 0;
            return false;
        }

        const float seconds = frames / sampleRate;
        const float blend = 1.0f - std::exp(-seconds * 1000.0f / settings.fadeMs);
        const StereoGain next{previous.left + (gain.left - previous.left) * blend,
                              previous.right + (gain.right - previous.right) * blend};
        const float nextCabin = cabin + (((mode & 1) ? 1.0f : 0.0f) - cabin) * blend;
        const float gainPeak = (std::max)({previous.left, previous.right, next.left, next.right});

        float norm = 1.0f;
        float peak = 0.0f;
        const bool needRms = settings.targetRms > 0.0f;
        if (needRms || gainPeak > 0.94f) {
            double energy = 0.0;
            if (input) {
                for (unsigned i = 0; i < 2 * frames; ++i) {
                    const float sample = input[i] / 32768.0f;
                    peak = (std::max)(peak, std::abs(sample));
                    if (needRms) energy += sample * sample;
                }
            }
            if (needRms) {
                const float blockPower = static_cast<float>(energy / (2 * frames));
                if (blockPower > 0.0001f) {
                    if (power <= 0) power = blockPower;
                    power += (1.0f - std::exp(-seconds / 4.0f)) * (blockPower - power);
                }
                if (power > 0.0f) {
                    norm = std::clamp(settings.targetRms / std::sqrt(power), settings.minNormalizationGain, 1.45f);
                }
            }
        }

        float scale = norm;
        if (needRms || gainPeak > 0.94f) {
            // A convex mix of the channels and the low-pass state stays below this bound.
            const float mixedPeak = (std::max)(peak, std::abs(filtered));
            if (mixedPeak * gainPeak * norm > 0.94f) {
                scale = 0.94f / (mixedPeak * gainPeak);
            }
        }

        for (unsigned i = 0; i < frames; ++i) {
            const float left = input ? input[2 * i] / 32768.0f : 0.0f;
            const float right = input ? input[2 * i + 1] / 32768.0f : 0.0f;
            const float mono = (left + right) * 0.5f;
            filtered += (mono - filtered) * lowPass;
            const float t = float(i + 1) / frames;
            const float dry = cabin + (nextCabin - cabin) * t;
            const float g = previous.left + (next.left - previous.left) * t;
            const float gr = previous.right + (next.right - previous.right) * t;
            emit(i, (filtered + (left - filtered) * dry) * g * scale,
                    (filtered + (right - filtered) * dry) * gr * scale);
        }
        previous = next;
        cabin = nextCabin;
        return true;
    }

    static short pcm(float value) { return static_cast<short>(std::clamp(value, -0.98f, 0.98f) * 32767); }
    static bool quiet(StereoGain gain) { return gain.left < 0.0001f && gain.right < 0.0001f; }
    SpatialParameters settings;
    float sampleRate;
    float lowPass, filtered = 0, power = 0, cabin = 0;
    StereoGain previous{};
};
}
