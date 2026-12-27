// SPDX-License-Identifier: GPL-3.0-or-later
#include "artwork_cache.h"
#include "artwork.h"
#include <algorithm>
#include <array>
#include <cstdint>
#include <cstdlib>
#include <cerrno>
#include <cstring>
#include <fcntl.h>
#include <memory>
#include <span>
#include <sys/stat.h>
#include <unistd.h>

namespace radio {
namespace {
constexpr uint32_t rotl32(uint32_t x, unsigned n) noexcept { return (x << n) | (x >> (32 - n)); }
constexpr uint32_t rotr32(uint32_t x, unsigned n) noexcept { return (x >> n) | (x << (32 - n)); }
uint32_t loadBE32(const unsigned char *p) noexcept {
    return (uint32_t(p[0]) << 24) | (uint32_t(p[1]) << 16) | (uint32_t(p[2]) << 8) | uint32_t(p[3]);
}
void storeBE32(unsigned char *p, uint32_t v) noexcept {
    p[0] = static_cast<unsigned char>(v >> 24);
    p[1] = static_cast<unsigned char>(v >> 16);
    p[2] = static_cast<unsigned char>(v >> 8);
    p[3] = static_cast<unsigned char>(v);
}

// FIPS 180-4 SHA-1 (avoids linking libcrypto.so.3 vs libcrypto.so.4 across distros).
std::array<unsigned char, 20> sha1(const void *src, size_t len) {
    const auto *data = static_cast<const unsigned char *>(src);
    uint32_t h[5] = {0x67452301u, 0xefcdab89u, 0x98badcfeu, 0x10325476u, 0xc3d2e1f0u};
    auto process = [&](const unsigned char block[64]) {
        uint32_t w[80];
        for (int i = 0; i < 16; ++i) w[i] = loadBE32(block + i * 4);
        for (int i = 16; i < 80; ++i) w[i] = rotl32(w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16], 1);
        uint32_t a = h[0], b = h[1], c = h[2], d = h[3], e = h[4];
        for (int i = 0; i < 80; ++i) {
            uint32_t f = 0, k = 0;
            if (i < 20)      { f = (b & c) | ((~b) & d); k = 0x5a827999u; }
            else if (i < 40) { f = b ^ c ^ d;            k = 0x6ed9eba1u; }
            else if (i < 60) { f = (b & c) | (b & d) | (c & d); k = 0x8f1bbcdcu; }
            else             { f = b ^ c ^ d;            k = 0xca62c1d6u; }
            const uint32_t t = rotl32(a, 5) + f + e + k + w[i];
            e = d; d = c; c = rotl32(b, 30); b = a; a = t;
        }
        h[0] += a; h[1] += b; h[2] += c; h[3] += d; h[4] += e;
    };
    size_t off = 0;
    while (len - off >= 64) { process(data + off); off += 64; }
    unsigned char tail[128]{};
    const size_t rem = len - off;
    if (rem) std::memcpy(tail, data + off, rem);
    tail[rem] = 0x80;
    const size_t total = (rem < 56) ? 64 : 128;
    const uint64_t bits = uint64_t(len) * 8;
    for (int i = 0; i < 8; ++i) tail[total - 1 - i] = static_cast<unsigned char>(bits >> (i * 8));
    for (size_t i = 0; i < total; i += 64) process(tail + i);
    std::array<unsigned char, 20> out{};
    for (int i = 0; i < 5; ++i) storeBE32(out.data() + i * 4, h[i]);
    return out;
}

// FIPS 180-4 SHA-256.
std::array<unsigned char, 32> sha256(const void *src, size_t len) {
    static constexpr uint32_t k[64] = {
        0x428a2f98u,0x71374491u,0xb5c0fbcfu,0xe9b5dba5u,0x3956c25bu,0x59f111f1u,0x923f82a4u,0xab1c5ed5u,
        0xd807aa98u,0x12835b01u,0x243185beu,0x550c7dc3u,0x72be5d74u,0x80deb1feu,0x9bdc06a7u,0xc19bf174u,
        0xe49b69c1u,0xefbe4786u,0x0fc19dc6u,0x240ca1ccu,0x2de92c6fu,0x4a7484aau,0x5cb0a9dcu,0x76f988dau,
        0x983e5152u,0xa831c66du,0xb00327c8u,0xbf597fc7u,0xc6e00bf3u,0xd5a79147u,0x06ca6351u,0x14292967u,
        0x27b70a85u,0x2e1b2138u,0x4d2c6dfcu,0x53380d13u,0x650a7354u,0x766a0abbu,0x81c2c92eu,0x92722c85u,
        0xa2bfe8a1u,0xa81a664bu,0xc24b8b70u,0xc76c51a3u,0xd192e819u,0xd6990624u,0xf40e3585u,0x106aa070u,
        0x19a4c116u,0x1e376c08u,0x2748774cu,0x34b0bcb5u,0x391c0cb3u,0x4ed8aa4au,0x5b9cca4fu,0x682e6ff3u,
        0x748f82eeu,0x78a5636fu,0x84c87814u,0x8cc70208u,0x90befffau,0xa4506cebu,0xbef9a3f7u,0xc67178f2u
    };
    const auto *data = static_cast<const unsigned char *>(src);
    uint32_t h[8] = {
        0x6a09e667u,0xbb67ae85u,0x3c6ef372u,0xa54ff53au,
        0x510e527fu,0x9b05688cu,0x1f83d9abu,0x5be0cd19u
    };
    auto process = [&](const unsigned char block[64]) {
        uint32_t w[64];
        for (int i = 0; i < 16; ++i) w[i] = loadBE32(block + i * 4);
        for (int i = 16; i < 64; ++i) {
            const uint32_t s0 = rotr32(w[i - 15], 7) ^ rotr32(w[i - 15], 18) ^ (w[i - 15] >> 3);
            const uint32_t s1 = rotr32(w[i - 2], 17) ^ rotr32(w[i - 2], 19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16] + s0 + w[i - 7] + s1;
        }
        uint32_t a = h[0], b = h[1], c = h[2], d = h[3], e = h[4], f = h[5], g = h[6], hh = h[7];
        for (int i = 0; i < 64; ++i) {
            const uint32_t s1 = rotr32(e, 6) ^ rotr32(e, 11) ^ rotr32(e, 25);
            const uint32_t ch = (e & f) ^ ((~e) & g);
            const uint32_t t1 = hh + s1 + ch + k[i] + w[i];
            const uint32_t s0 = rotr32(a, 2) ^ rotr32(a, 13) ^ rotr32(a, 22);
            const uint32_t maj = (a & b) ^ (a & c) ^ (b & c);
            const uint32_t t2 = s0 + maj;
            hh = g; g = f; f = e; e = d + t1;
            d = c; c = b; b = a; a = t1 + t2;
        }
        h[0] += a; h[1] += b; h[2] += c; h[3] += d;
        h[4] += e; h[5] += f; h[6] += g; h[7] += hh;
    };
    size_t off = 0;
    while (len - off >= 64) { process(data + off); off += 64; }
    unsigned char tail[128]{};
    const size_t rem = len - off;
    if (rem) std::memcpy(tail, data + off, rem);
    tail[rem] = 0x80;
    const size_t total = (rem < 56) ? 64 : 128;
    const uint64_t bits = uint64_t(len) * 8;
    for (int i = 0; i < 8; ++i) tail[total - 1 - i] = static_cast<unsigned char>(bits >> (i * 8));
    for (size_t i = 0; i < total; i += 64) process(tail + i);
    std::array<unsigned char, 32> out{};
    for (int i = 0; i < 8; ++i) storeBE32(out.data() + i * 4, h[i]);
    return out;
}

// Chromium net/disk_cache/simple: v5 header, key, body, EOF, HTTP metadata,
// optional SHA256(key), EOF. Fields are little endian; EOF records are 24 bytes.
uint64_t number(std::span<const unsigned char> b, size_t offset, size_t size) {
    uint64_t value=0;
    for (size_t i=0;i<size;++i) value|=uint64_t(b[offset+i])<<(8*i);
    return value;
}
std::vector<unsigned char> readEntry(const std::filesystem::path& root, const std::string& key) {
    const auto digest1=sha1(key.data(),key.size());
    std::string name;
    constexpr char hex[]="0123456789abcdef";
    for (int i=7;i>=0;--i) { name+=hex[digest1[i]>>4]; name+=hex[digest1[i]&15]; }
    const int fd=open((root/(name+"_0")).c_str(),O_RDONLY|O_CLOEXEC|O_NONBLOCK);
    if (fd<0) return {};
    const auto closeFd=[](const int* p){close(*p);};
    const std::unique_ptr<const int,decltype(closeFd)> handle(&fd,closeFd);
    struct stat stat{};
    if (fstat(fd,&stat) || !S_ISREG(stat.st_mode) || stat.st_size<72 ||
        uint64_t(stat.st_size)>Artwork::maxBytes+65536) return {};
    std::vector<unsigned char> b(static_cast<size_t>(stat.st_size));
    size_t read=0;
    while (read<b.size()) {
        const auto n=::read(fd,b.data()+read,b.size()-read);
        if (n<0 && errno==EINTR) continue;
        if (n<=0) return {};
        read+=size_t(n);
    }
    constexpr uint64_t header=0xfcfb6d1ba7725c30ull, eof=0xf4fa6f45970d41d8ull;
    if (number(b,0,8)!=header || number(b,8,4)!=5 || number(b,12,4)!=key.size() ||
        key.size()>b.size()-72 || !std::equal(key.begin(),key.end(),b.begin()+24)) return {};
    const size_t end=b.size()-24;
    if (number(b,end,8)!=eof) return {};
    const auto flags=number(b,end+8,4), metadata=number(b,end+16,4);
    if (flags&~3ull) return {};
    const size_t hashSize=flags&2 ? 32 : 0;
    const size_t begin=24+key.size();
    if (metadata+hashSize+24>end-begin) return {};
    const size_t bodyEnd=end-metadata-hashSize-24;
    if (bodyEnd-begin>Artwork::maxBytes || number(b,bodyEnd,8)!=eof ||
        number(b,bodyEnd+8,4)>1 || number(b,bodyEnd+16,4)!=0) return {};
    if (hashSize) {
        const auto digest256=sha256(key.data(),key.size());
        if (!std::equal(digest256.begin(),digest256.end(),b.begin()+end-32)) return {};
    }
    return {b.begin()+begin,b.begin()+bodyEnd};
}
}
std::vector<std::filesystem::path> spotifyCacheRoots() {
    std::vector<std::filesystem::path> bases, roots;
    const char *home=std::getenv("HOME"), *xdg=std::getenv("XDG_CACHE_HOME");
    if (xdg && std::filesystem::path(xdg).is_absolute()) bases.emplace_back(std::filesystem::path(xdg)/"spotify");
    else if (home) bases.emplace_back(std::filesystem::path(home)/".cache/spotify");
    if (home) bases.emplace_back(std::filesystem::path(home)/".var/app/com.spotify.Client/cache/spotify");
    for (const auto& base:bases)
        for (const auto* profile:{"Browser", "Default"}) roots.push_back(base/profile/"Cache/Cache_Data");
    return roots;
}
std::vector<unsigned char> cachedArtwork(const std::string& url, const std::vector<std::filesystem::path>& roots) {
    constexpr std::string_view prefix="https://i.scdn.co/image/";
    if (!url.starts_with(prefix)) return {};
    const auto id=url.substr(prefix.size());
    if (id.size()!=40 || !std::all_of(id.begin(),id.end(),[](char c){return (c>='0' && c<='9') || (c>='a' && c<='f');})) return {};
    std::vector<std::string> urls{url};
    // Spotify's album image IDs share their content suffix across these sizes.
    // The desktop may cache only the small now-playing thumbnail.
    if (id.starts_with("ab67616d")) {
        for (const auto* size:{"0000b273", "00001e02", "00004851", "000011eb"}) {
            auto candidate=std::string(prefix)+"ab67616d"+size+id.substr(16);
            if (candidate!=url) urls.push_back(std::move(candidate));
        }
    }
    for (const auto& candidate:urls) {
        for (const auto& root:roots) {
            auto bytes=readEntry(root,"1/0/_dk_https://spotify.com https://spotify.com "+candidate);
            if (!bytes.empty()) return bytes;
        }
    }
    return {};
}
}
