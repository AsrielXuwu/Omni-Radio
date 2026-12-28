// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once
#include "controller.h"
#include "player_config.h"
#include <memory>
#include <atomic>
#include <string>
#include <filesystem>
#include "SpatialParameters.h"
namespace radio {
struct AudioConfig {
    spotify_radio::SpatialParameters spatial;
    std::filesystem::path dataDir;
    PlayerConfig player;
    // Use SpatialParameters defaults (fixed calibrated gain, targetRms = 0) so
    // tune-in / unpause / opening the radio never spikes before settling.
    AudioConfig() = default;
};
struct AudioStats {
    uint64_t captured{}, rendered{}, underruns{}, overruns{};
    uint32_t routed{};
    std::string status;
    std::string diag;
};
// All public methods called by the desktop worker only. PipeWire callbacks own
// graph state under its thread-loop lock; realtime processing never takes it.
class PipeWireAudio {
    struct Impl;
    std::unique_ptr<Impl> impl_;
public:
    explicit PipeWireAudio(const AudioConfig&, sr_output, const std::atomic<bool> *emergencyMute = nullptr, const std::atomic<bool> *hostPaused = nullptr);
    ~PipeWireAudio();
    PipeWireAudio(const PipeWireAudio&) = delete;
    void update(MixState);
    AudioStats service(uint32_t playerPid);
};
}
