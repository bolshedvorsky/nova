// Checks the C++ runtime on Nova. Prints one line per feature; exit status 0 = everything passed.
#include <algorithm>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <functional>
#include <map>
#include <memory>
#include <new>
#include <optional>
#include <string>
#include <unordered_map>
#include <variant>
#include <vector>

static int fails;
static void check(const char *what, bool ok) {
    std::printf("%-28s %s\n", what, ok ? "ok" : "FAIL");
    fails += !ok;
}

// global objects: constructed before main, in order of definition, destroyed after it in reverse
static int sequence;
struct Global {
    std::string name;
    int order;
    Global(const char *n) : name(n), order(++sequence) {}
    ~Global() { std::printf("destroy %s\n", name.c_str()); }
};
static Global first("first global (long enough to live on the heap)");
static Global second("second global (long enough to live on the heap)");
// more than the 32 handlers a fixed atexit table would hold
static int destroyed;
struct Counted {
    ~Counted() { if (++destroyed == 40) std::printf("40 of 40 array statics destroyed\n"); }
};
template <int N> static void touch() { static Counted c; (void)c; if constexpr (N > 1) touch<N - 1>(); }

struct Shape { virtual ~Shape() = default; virtual int area() const = 0; };
struct Square : Shape { int side; explicit Square(int s) : side(s) {} int area() const override { return side * side; } };
struct alignas(64) Wide { char bytes[64]; };

int main() {
    check("global constructors", first.order == 1 && second.order == 2);
    touch<40>();

    std::string s = "Nova";
    for (int i = 0; i < 100; i++) s += std::to_string(i);
    check("string", s.size() == 4 + 10 + 180 && s.find("Nova0123") == 0 && std::stoi("-4321") == -4321);

    std::vector<int> v;
    for (int i = 0; i < 100000; i++) v.push_back((i * 7919) % 100000);
    std::sort(v.begin(), v.end());
    check("vector and sort", v.front() == 0 && v.back() == 99999 && std::is_sorted(v.begin(), v.end()));

    std::map<std::string, int> m;
    std::unordered_map<int, std::string> u;
    for (int i = 0; i < 1000; i++) { m["k" + std::to_string(i)] = i; u[i] = std::to_string(i); }
    check("map and unordered_map", m.size() == 1000 && m.at("k777") == 777 && u.at(999) == "999");

    std::unique_ptr<Shape> shape = std::make_unique<Square>(12);
    auto shared = std::make_shared<std::vector<int>>(10, 3);
    std::function<int(int)> add = [shared](int x) { return x + (*shared)[0]; };
    check("virtual and smart pointers", shape->area() == 144 && add(4) == 7 && shared.use_count() == 2);

    std::optional<int> none;
    std::variant<int, std::string> var = std::string("text");
    check("optional and variant", !none && none.value_or(5) == 5 && std::get<std::string>(var) == "text");

    std::wstring w = L"wide € text";
    check("wide strings", w.size() == 11 && w[5] == 0x20AC && w.find(L"text") == 7);

    auto big = std::make_unique<Wide[]>(3);
    check("over-aligned new", reinterpret_cast<std::uintptr_t>(big.get()) % 64 == 0);
    char *huge = new (std::nothrow) char[std::size_t(1) << 40];
    check("nothrow new fails cleanly", huge == nullptr);

    static std::vector<std::string> once(3, "function static");
    check("function-local static", once.size() == 3 && once[2] == "function static");

    std::printf("cxxtest: %s\n", fails ? "FAILED" : "OK");
    return fails ? 1 : 0;
}
