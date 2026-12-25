// Read before each file of Luau (.cargo/config.toml): the functions whose last digit depends on the
// system library, or on the processor, are those of src/maths.rs. The others (sqrt, floor, fmod,
// ldexp…) are exact everywhere.
#pragma once

#include <cmath>
#include <math.h>

#define KASSETS_ONE(name) \
    extern "C" double kassets_##name(double); \
    namespace std { using ::kassets_##name; }
#define KASSETS_TWO(name) \
    extern "C" double kassets_##name(double, double); \
    namespace std { using ::kassets_##name; }

KASSETS_ONE(sin)
KASSETS_ONE(cos)
KASSETS_ONE(tan)
KASSETS_ONE(asin)
KASSETS_ONE(acos)
KASSETS_ONE(atan)
KASSETS_ONE(sinh)
KASSETS_ONE(cosh)
KASSETS_ONE(tanh)
KASSETS_ONE(exp)
KASSETS_ONE(log)
KASSETS_ONE(log2)
KASSETS_ONE(log10)
KASSETS_TWO(atan2)
KASSETS_TWO(pow)

#define sin(x) kassets_sin(x)
#define cos(x) kassets_cos(x)
#define tan(x) kassets_tan(x)
#define asin(x) kassets_asin(x)
#define acos(x) kassets_acos(x)
#define atan(x) kassets_atan(x)
#define sinh(x) kassets_sinh(x)
#define cosh(x) kassets_cosh(x)
#define tanh(x) kassets_tanh(x)
#define exp(x) kassets_exp(x)
#define log(x) kassets_log(x)
#define log2(x) kassets_log2(x)
#define log10(x) kassets_log10(x)
#define atan2(y, x) kassets_atan2(y, x)
#define pow(x, y) kassets_pow(x, y)
