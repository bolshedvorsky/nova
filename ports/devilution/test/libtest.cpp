// Checks DevilutionX's libraries: round trips through zlib, bzip2 and libpng, a fmt format, and files read from an MPQ
// archive. `libtest <archive.mpq> <name>...` prints each file's size and CRC32, to compare between the Mac and Nova.
#include <algorithm>
#include <cstdio>
#include <cstring>
#include <string>
#include <vector>
#include <bzlib.h>
#include <fmt/format.h>
#include <libmpq/mpq.h>
#include <png.h>
#include <zlib.h>

static int fails;
static void check(const char *what, bool ok) {
    std::printf("%-8s %s\n", what, ok ? "ok" : "FAIL");
    fails += !ok;
}

int main(int argc, char **argv) {
    std::vector<unsigned char> data(64 * 64 * 4);
    for (size_t i = 0; i < data.size(); i++) data[i] = static_cast<unsigned char>((i * 7 + i / 256) & 0xFF);

    std::vector<unsigned char> packed(data.size() * 2), back(data.size());
    uLongf plen = packed.size(), blen = back.size();
    check("zlib", compress(packed.data(), &plen, data.data(), data.size()) == Z_OK && plen < data.size() &&
                      uncompress(back.data(), &blen, packed.data(), plen) == Z_OK && blen == data.size() && back == data);

    unsigned bplen = packed.size(), bblen = back.size();
    std::fill(back.begin(), back.end(), 0);
    check("bzip2", BZ2_bzBuffToBuffCompress(reinterpret_cast<char *>(packed.data()), &bplen, reinterpret_cast<char *>(data.data()),
                                            data.size(), 9, 0, 0) == BZ_OK &&
                       BZ2_bzBuffToBuffDecompress(reinterpret_cast<char *>(back.data()), &bblen,
                                                  reinterpret_cast<char *>(packed.data()), bplen, 0, 0) == BZ_OK &&
                       back == data);

    png_image image{};
    image.version = PNG_IMAGE_VERSION;
    image.width = image.height = 64;
    image.format = PNG_FORMAT_RGBA;
    png_alloc_size_t size = packed.size();
    bool ok = png_image_write_to_memory(&image, packed.data(), &size, 0, data.data(), 0, nullptr);
    png_image in{};
    in.version = PNG_IMAGE_VERSION;
    std::fill(back.begin(), back.end(), 0);
    ok = ok && png_image_begin_read_from_memory(&in, packed.data(), size);
    in.format = PNG_FORMAT_RGBA;
    check("libpng", ok && in.width == 64 && png_image_finish_read(&in, nullptr, back.data(), 0, nullptr) && back == data);

    std::string s = fmt::format("{:>6}|{:04}|{:.2f}|{}", "ab", 42, 3.14159, -7);
    check("fmt", s == "    ab|0042|3.14|-7");

    if (argc > 2) {
        mpq_archive_s *a = nullptr;
        int err = libmpq__archive_open(&a, argv[1], -1);
        check("open", err == 0);
        for (int i = 2; err == 0 && i < argc; i++) {
            uint32_t n = 0;
            libmpq__off_t len = 0, got = 0;
            int e = libmpq__file_number(a, argv[i], &n);
            if (!e) e = libmpq__file_size_unpacked(a, n, &len);
            std::vector<unsigned char> out(len ? len : 1);
            if (!e) e = libmpq__file_read_with_filename(a, n, argv[i], out.data(), len, &got);
            if (e) { std::printf("%s: %s\n", argv[i], libmpq__strerror(e)); fails++; continue; }
            std::printf("%s: %lld bytes, crc %08lx\n", argv[i], static_cast<long long>(got),
                        static_cast<unsigned long>(crc32(0, out.data(), got)));
        }
        if (a) libmpq__archive_close(a);
    }
    std::printf("libtest: %s\n", fails ? "FAILED" : "OK");
    return fails ? 1 : 0;
}
