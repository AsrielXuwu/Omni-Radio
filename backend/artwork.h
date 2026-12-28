// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once
#include <atomic>
#include <condition_variable>
#include <cstdint>
#include <mutex>
#include <string>
#include <thread>
#include <vector>
namespace radio {
// Pure helpers exposed for unit testing.
std::string decodeFileArtworkPath(const std::string& url);
bool allowedHttpsArtworkUrl(const std::string& url,
    const std::vector<std::string>& extraHosts, bool allowAnyHttps);
std::vector<unsigned char> readLocalArtworkFile(const std::string& url,
    const std::atomic<bool>* stop = nullptr,
    const std::atomic<uint64_t>* generation = nullptr,
    uint64_t expected = 0);

// Only the latest track can publish. Local reads and HTTPS handoffs never block audio.
class Artwork {
    std::mutex mutex_;
    std::condition_variable wake_;
    std::atomic<bool> stop_{};
    std::atomic<uint64_t> generation_{};
    std::string key_, url_;
    std::vector<std::string> extraHosts_;
    bool allowAnyHttps_{};
    bool pending_{};
    bool httpsPending_{};
    uint64_t httpsGen_{};
    std::string httpsUrl_;
    uint64_t revision_{};
    std::vector<unsigned char> bytes_;
    std::thread worker_;
    void run() noexcept;
public:
    static constexpr size_t maxBytes = 4 * 1024 * 1024;
    static constexpr size_t maxUrlBytes = 8192;
    Artwork();
    ~Artwork();
    void setConfig(std::vector<std::string> extraHosts, bool allowAnyHttps);
    void request(const std::string& track, const std::string& url);
    // Returns true when a new HTTPS request (or empty URL cancel signal) is ready for the host HTTP API.
    bool takeHttpsRequest(uint64_t& gen, std::string& url);
    // Accepts decoded-candidate image bytes fetched externally (e.g. via ABI 1.6 host.http).
    bool submit(uint64_t gen, std::vector<unsigned char> bytes);
    uint64_t revision();
    size_t copy(uint64_t revision, unsigned char *out, size_t capacity);
};
}