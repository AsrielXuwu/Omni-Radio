// SPDX-License-Identifier: GPL-3.0-or-later
#include "artwork.h"
#include "artwork_cache.h"
#include <algorithm>
#include <cctype>
#include <cstring>
#include <filesystem>
#include <fstream>

namespace radio {
namespace {
std::string asciiLower(std::string s) {
    for (char& c : s) {
        c = static_cast<char>(std::tolower(static_cast<unsigned char>(c)));
    }
    return s;
}
int hexDigit(char c) {
    if (c >= '0' && c <= '9') return c - '0';
    if (c >= 'a' && c <= 'f') return 10 + (c - 'a');
    if (c >= 'A' && c <= 'F') return 10 + (c - 'A');
    return -1;
}
bool image(const std::vector<unsigned char>& b) {
    const bool png = b.size() >= 24 && !std::memcmp(b.data(), "\x89PNG\r\n\x1a\n", 8);
    const bool jpeg = b.size() >= 3 && b[0] == 0xff && b[1] == 0xd8 && b[2] == 0xff;
    const bool webp = b.size() >= 12 && !std::memcmp(b.data(), "RIFF", 4) && !std::memcmp(b.data() + 8, "WEBP", 4);
    // The host validates dimensions and decodes the bounded image.
    return png || jpeg || webp;
}
bool isPrintableAscii(const std::string& s) {
    return !s.empty() && std::all_of(s.begin(), s.end(), [](unsigned char c) {
        return c >= 0x21 && c <= 0x7e;
    });
}
bool hostMatchesDomain(const std::string& host, const std::string& domain) {
    const auto d = asciiLower(domain);
    return !d.empty() && (host == d || (host.size() > d.size() && host.ends_with("." + d)));
}
}

std::string decodeFileArtworkPath(const std::string& url) {
    if (url.size() < 8 || asciiLower(url.substr(0, 7)) != "file://") return {};
    const auto rest = url.substr(7);
    const auto slash = rest.find('/');
    if (slash == std::string::npos) return {};
    const auto authority = asciiLower(rest.substr(0, slash));
    if (authority.find('@') != std::string::npos) return {};
    if (!authority.empty() && authority != "localhost") return {};
    std::string rawPath = rest.substr(slash);
    const auto q = rawPath.find_first_of("?#");
    if (q != std::string::npos) rawPath.resize(q);
    std::string out;
    out.reserve(rawPath.size());
    for (size_t i = 0; i < rawPath.size(); ++i) {
        if (rawPath[i] == '%') {
            if (i + 2 >= rawPath.size()) return {};
            const int hi = hexDigit(rawPath[i + 1]);
            const int lo = hexDigit(rawPath[i + 2]);
            if (hi < 0 || lo < 0) return {};
            const unsigned char byte = static_cast<unsigned char>((hi << 4) | lo);
            if (byte == 0) return {};
            out.push_back(static_cast<char>(byte));
            i += 2;
        } else {
            out.push_back(rawPath[i]);
        }
    }
    if (out.empty() || out[0] != '/') return {};
    return out;
}

bool allowedHttpsArtworkUrl(const std::string& url,
    const std::vector<std::string>& extraHosts, bool allowAnyHttps) {
    if (url.size() <= 8 || url.size() > Artwork::maxUrlBytes || !isPrintableAscii(url)) return false;
    if (asciiLower(url.substr(0, 8)) != "https://") return false;
    const auto rest = url.substr(8);
    const auto endAuth = rest.find_first_of("/?#");
    const auto authority = endAuth == std::string::npos ? rest : rest.substr(0, endAuth);
    if (authority.empty() || authority.find('@') != std::string::npos) return false;
    std::string host;
    std::string port;
    if (authority.front() == '[') {
        // Reject bare IPv6 literals unless allowAnyHttps is explicitly enabled.
        const auto close = authority.find(']');
        if (close == std::string::npos) return false;
        host = authority.substr(0, close + 1);
        if (close + 1 < authority.size()) {
            if (authority[close + 1] != ':') return false;
            port = authority.substr(close + 2);
        }
    } else {
        const auto colon = authority.find(':');
        if (colon == std::string::npos) {
            host = authority;
        } else {
            if (authority.find(':', colon + 1) != std::string::npos) return false;
            host = authority.substr(0, colon);
            port = authority.substr(colon + 1);
        }
    }
    if (!port.empty() && port != "443") return false;
    host = asciiLower(host);
    if (host.empty()) return false;
    if (allowAnyHttps) return true;
    static constexpr const char* kBuiltinDomains[] = {
        "gtimg.cn", "qq.com", "music.126.net", "126.net",
        "mzstatic.com", "kugou.com", "kuwo.cn", "scdn.co", "spotifycdn.com",
    };
    for (const char* domain : kBuiltinDomains) {
        if (hostMatchesDomain(host, domain)) return true;
    }
    for (const auto& domain : extraHosts) {
        if (hostMatchesDomain(host, domain)) return true;
    }
    return false;
}

std::vector<unsigned char> readLocalArtworkFile(const std::string& url,
    const std::atomic<bool>* stop,
    const std::atomic<uint64_t>* generation,
    uint64_t expected) {
    const auto pathStr = decodeFileArtworkPath(url);
    if (pathStr.empty()) return {};
    std::error_code ec;
    const std::filesystem::path path(pathStr);
    if (!std::filesystem::is_regular_file(path, ec) || ec) return {};
    const auto fileSize = std::filesystem::file_size(path, ec);
    if (ec || fileSize == 0 || fileSize > Artwork::maxBytes) return {};
    std::ifstream file(path, std::ios::binary);
    if (!file) return {};
    // Always read into a fresh buffer so retries after a partial flush never concatenate stale bytes.
    std::vector<unsigned char> bytes;
    bytes.reserve(static_cast<size_t>(fileSize));
    unsigned char chunk[16384];
    while (file) {
        if (stop && stop->load()) return {};
        if (generation && generation->load() != expected) return {};
        file.read(reinterpret_cast<char*>(chunk), sizeof(chunk));
        const auto n = file.gcount();
        if (n <= 0) break;
        const auto count = static_cast<size_t>(n);
        if (count > Artwork::maxBytes - bytes.size()) return {};
        bytes.insert(bytes.end(), chunk, chunk + count);
    }
    return image(bytes) ? std::move(bytes) : std::vector<unsigned char>{};
}

Artwork::Artwork() {
    worker_ = std::thread([this] { run(); });
}
Artwork::~Artwork() {
    stop_.store(true);
    wake_.notify_all();
    if (worker_.joinable()) worker_.join();
}
void Artwork::setConfig(std::vector<std::string> extraHosts, bool allowAnyHttps) {
    std::lock_guard lock(mutex_);
    if (extraHosts_ == extraHosts && allowAnyHttps_ == allowAnyHttps) return;
    extraHosts_ = std::move(extraHosts);
    allowAnyHttps_ = allowAnyHttps;
    if (!url_.empty()) {
        bytes_.clear();
        ++revision_;
        ++generation_;
        httpsGen_ = generation_.load();
        httpsUrl_.clear();
        httpsPending_ = true;
        pending_ = true;
        wake_.notify_all();
    }
}
void Artwork::request(const std::string& key, const std::string& url) {
    std::lock_guard lock(mutex_);
    if (key_ == key && url_ == url) return;
    key_ = key;
    url_ = url;
    bytes_.clear();
    ++revision_;
    ++generation_;
    httpsGen_ = generation_.load();
    httpsUrl_.clear();
    httpsPending_ = true;
    pending_ = !url.empty();
    wake_.notify_all();
}
bool Artwork::takeHttpsRequest(uint64_t& gen, std::string& url) {
    std::lock_guard lock(mutex_);
    if (!httpsPending_) return false;
    httpsPending_ = false;
    gen = httpsGen_;
    url = httpsUrl_;
    return true;
}
bool Artwork::submit(uint64_t gen, std::vector<unsigned char> bytes) {
    if (!image(bytes) || bytes.size() > maxBytes) return false;
    std::lock_guard lock(mutex_);
    if (stop_.load() || gen != generation_.load()) return false;
    bytes_ = std::move(bytes);
    ++revision_;
    return true;
}
uint64_t Artwork::revision() {
    std::lock_guard lock(mutex_);
    return revision_;
}
size_t Artwork::copy(uint64_t revision, unsigned char* out, size_t capacity) {
    std::lock_guard lock(mutex_);
    if (revision != revision_) return 0;
    if (out && capacity >= bytes_.size()) std::memcpy(out, bytes_.data(), bytes_.size());
    return bytes_.size();
}
void Artwork::run() noexcept {
    try {
        const auto roots = spotifyCacheRoots();
        while (!stop_.load()) {
            std::unique_lock lock(mutex_);
            wake_.wait(lock, [&] { return stop_.load() || pending_; });
            if (stop_.load()) return;
            const auto generation = generation_.load();
            const auto url = url_;
            const auto extraHosts = extraHosts_;
            const bool allowAnyHttps = allowAnyHttps_;
            pending_ = false;
            lock.unlock();

            const bool isFile = url.size() >= 7 && asciiLower(url.substr(0, 7)) == "file://";
            auto bytes = cachedArtwork(url, roots);
            if (!image(bytes) && isFile) {
                bytes = readLocalArtworkFile(url, &stop_, &generation_, generation);
            }
            if (!image(bytes) && !isFile && allowedHttpsArtworkUrl(url, extraHosts, allowAnyHttps)) {
                // Delegate HTTPS GET to PengVIn ABI 1.6 host.http (outside the title's network sandbox).
                std::lock_guard submitLock(mutex_);
                if (generation == generation_.load() && !stop_.load()) {
                    httpsGen_ = generation;
                    httpsUrl_ = url;
                    httpsPending_ = true;
                }
            }
            lock.lock();
            // Electron/Chromium may still be flushing a temporary file:// cover image
            // right after publishing MPRIS metadata; Spotify may also populate its cache late.
            for (int attempt = 0;
                 !image(bytes) && bytes_.empty() && attempt < (isFile ? 5 : 10) && generation == generation_.load() && !stop_.load();
                 ++attempt) {
                if (wake_.wait_for(lock, std::chrono::milliseconds(isFile ? 200 : 500),
                        [&] { return stop_.load() || generation != generation_.load(); })) {
                    break;
                }
                lock.unlock();
                bytes = isFile
                    ? readLocalArtworkFile(url, &stop_, &generation_, generation)
                    : cachedArtwork(url, roots);
                lock.lock();
            }
            if (generation == generation_.load() && !stop_.load() && image(bytes)) {
                bytes_ = std::move(bytes);
                ++revision_;
            }
        }
    } catch (...) { /* Failed artwork leaves the station logo; audio continues. */ }
}
}
