// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once
#include "player_config.h"
#include <string>
#include <cstdint>
#include <vector>
struct DBusConnection;
namespace radio {
struct Track { std::string title, artist, status, id, artwork; bool control{}, next{}, previous{}, play{}, pause{}; };
struct MprisCandidate { std::string name, identity; };
class Mpris {
    DBusConnection *bus_{};
public:
    Mpris();
    ~Mpris();
    Mpris(const Mpris&) = delete;
    Mpris& operator=(const Mpris&) = delete;
    std::vector<MprisCandidate> players(const PlayerConfig& config);
    std::vector<MprisCandidate> allPlayers();
    std::string status(const std::string& player);
    std::string owner(const std::string& player);
    uint32_t pid(const std::string& owner);
    bool changed(); // Nonblocking signal drain; throws on disconnect.
    Track read(const std::string& player);
    bool command(const std::string& player, const std::string& method);
};
}
