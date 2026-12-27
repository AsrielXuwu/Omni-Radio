// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once
#include <algorithm>
#include <cctype>
#include <cstdint>
#include <string>
#include <vector>
#include "spotify_radio.h"

namespace radio {
inline std::string lowerCopy(std::string s) {
    std::transform(s.begin(), s.end(), s.begin(),
                   [](unsigned char c) { return char(std::tolower(c)); });
    return s;
}
inline std::string trimCopy(const std::string& s) {
    size_t start = 0;
    while (start < s.size() && std::isspace(static_cast<unsigned char>(s[start]))) ++start;
    size_t end = s.size();
    while (end > start && std::isspace(static_cast<unsigned char>(s[end - 1]))) --end;
    return s.substr(start, end - start);
}
inline std::vector<std::string> splitCsvLower(const std::string& csv) {
    std::vector<std::string> out;
    size_t pos = 0;
    while (pos <= csv.size()) {
        const auto comma = csv.find(',', pos);
        const auto part = trimCopy(csv.substr(pos, comma == std::string::npos ? std::string::npos : comma - pos));
        if (!part.empty()) out.push_back(lowerCopy(part));
        if (comma == std::string::npos) break;
        pos = comma + 1;
    }
    return out;
}
struct PlayerConfig {
    bool autoMode{false};
    bool matchByPid{false};
    bool excludeBrowsers{true};
    bool allowAnyHttpsArtwork{false};
    std::vector<std::string> mprisNames{"folia", "folia-major"};
    std::vector<std::string> mprisIdentities{"folia", "folia-major"};
    std::vector<std::string> audioNames{"folia", "folia-major"};
    std::vector<std::string> audioBinaries{"folia", "folia-major"};
    std::vector<std::string> priority;
    std::vector<std::string> artworkHosts;
    std::string label{"Folia"};

    static PlayerConfig fromC(const sr_player_config& c) {
        auto bounded = [](const char *p, size_t n) {
            size_t len = 0;
            while (len < n && p[len] != 0) ++len;
            return std::string(p, len);
        };
        PlayerConfig out;
        out.autoMode = (c.mode == SR_PLAYER_MODE_AUTO);
        out.matchByPid = (c.flags & SR_PLAYER_FLAG_MATCH_BY_PID) != 0;
        out.excludeBrowsers = (c.flags & SR_PLAYER_FLAG_EXCLUDE_BROWSERS) != 0;
        out.allowAnyHttpsArtwork = (c.flags & SR_PLAYER_FLAG_ALLOW_ANY_HTTPS) != 0;
        out.mprisNames = splitCsvLower(bounded(c.mpris_names, sizeof(c.mpris_names)));
        out.mprisIdentities = splitCsvLower(bounded(c.mpris_identities, sizeof(c.mpris_identities)));
        out.audioNames = splitCsvLower(bounded(c.audio_names, sizeof(c.audio_names)));
        out.audioBinaries = splitCsvLower(bounded(c.audio_binaries, sizeof(c.audio_binaries)));
        out.priority = splitCsvLower(bounded(c.priority, sizeof(c.priority)));
        out.artworkHosts = splitCsvLower(bounded(c.artwork_hosts, sizeof(c.artwork_hosts)));
        const auto lbl = trimCopy(bounded(c.label, sizeof(c.label)));
        out.label = lbl.empty() ? (out.autoMode ? "Player" : "Custom") : lbl;
        return out;
    }
};

inline bool mprisBusMatchesToken(const std::string& lowerBus, const std::string& token) {
    constexpr const char *kPrefix = "org.mpris.mediaplayer2.";
    if (token.starts_with(kPrefix)) {
        return lowerBus == token || lowerBus.starts_with(token + ".");
    }
    const std::string full = std::string(kPrefix) + token;
    return lowerBus == full || lowerBus.starts_with(full + ".");
}

inline bool mprisIdentityMatchesToken(const std::string& lowerId, const std::string& token) {
    if (lowerId.empty()) return false;
    return lowerId == token || lowerId.starts_with(token + " ") || lowerId.starts_with(token + "-");
}

inline bool isKnownBrowserBusOrIdentity(const std::string& lowerBus, const std::string& lowerId) {
    static const char *const kBrowserBus[] = {
        "chromium", "google-chrome", "chrome", "firefox", "mozilla", "zen",
        "brave", "microsoft-edge", "edge", "opera", "vivaldi", "librewolf",
        "waterfox", "floorp", "arc"
    };
    static const char *const kBrowserIds[] = {
        "chromium", "google chrome", "chrome", "firefox", "mozilla firefox",
        "zen", "zen browser", "brave", "microsoft edge", "edge", "opera",
        "vivaldi", "librewolf", "waterfox", "floorp", "arc"
    };
    bool busLooksBrowser = false;
    for (const char *tok : kBrowserBus) {
        if (mprisBusMatchesToken(lowerBus, tok)) { busLooksBrowser = true; break; }
    }
    if (!busLooksBrowser) return false;
    // Electron apps (Folia, Quaver, YAQMC, etc.) often expose chromium.instance<PID>
    // while setting Identity to the music app's own name.
    if (lowerId.empty()) return true;
    for (const char *tok : kBrowserIds) {
        if (mprisIdentityMatchesToken(lowerId, tok)) return true;
    }
    return false;
}
}
