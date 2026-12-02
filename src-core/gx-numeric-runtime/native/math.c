/* System libm and floating environment are one native operation authority.
 * No Python callback, shared mutable state or second evaluation occurs here. */
#include <errno.h>
#include <fenv.h>
#include <math.h>
#include <stddef.h>
#include <stdint.h>

#ifdef _MSC_VER
#pragma fenv_access(on)
#else
#pragma STDC FENV_ACCESS ON
#endif

enum {
    GX_LN = 1,
    GX_LOG2 = 2,
    GX_LOG10 = 3,
    GX_SQRT = 4,
    GX_EXP = 5,
    GX_EXP2 = 6,
    GX_SINH = 7,
    GX_ASINH = 8,
    GX_EXPM1 = 9,
    GX_LOG1P = 10,
    GX_POWER = 11
};
enum {
    GX_OK = 0,
    GX_DECLARATION = 1,
    GX_SAVE_ENV = 2,
    GX_RESTORE_ENV = 3
};

static uint32_t status_bits(int flags) {
    return ((flags & FE_DIVBYZERO) ? 1u : 0u) |
           ((flags & FE_OVERFLOW) ? 2u : 0u) |
           ((flags & FE_UNDERFLOW) ? 4u : 0u) |
           ((flags & FE_INVALID) ? 8u : 0u);
}

static double evaluate_f64(uint32_t operation, double x, double y) {
    switch (operation) {
    case GX_LN:    return log(x);
    case GX_LOG2:  return log2(x);
    case GX_LOG10: return log10(x);
    case GX_SQRT:  return sqrt(x);
    case GX_EXP:   return exp(x);
    case GX_EXP2:  return exp2(x);
    case GX_SINH:  return sinh(x);
    case GX_ASINH: return asinh(x);
    case GX_EXPM1: return expm1(x);
    case GX_LOG1P: return log1p(x);
    case GX_POWER: return pow(x, y);
    default:      return 0.;
    }
}

static float evaluate_f32(uint32_t operation, float x, float y) {
    switch (operation) {
    case GX_LN:    return logf(x);
    case GX_LOG2:  return log2f(x);
    case GX_LOG10: return log10f(x);
    case GX_SQRT:  return sqrtf(x);
    case GX_EXP:   return expf(x);
    case GX_EXP2:  return exp2f(x);
    case GX_SINH:  return sinhf(x);
    case GX_ASINH: return asinhf(x);
    case GX_EXPM1: return expm1f(x);
    case GX_LOG1P: return log1pf(x);
    case GX_POWER: return powf(x, y);
    default:      return 0.f;
    }
}

#define DEFINE_BATCH(SUFFIX, TYPE)                                               \
int gx_numeric_##SUFFIX(                                                         \
    uint32_t operation, const TYPE *left, const TYPE *right,                      \
    size_t count, TYPE *output, uint32_t *flags                                   \
) {                                                                             \
    fenv_t saved;                                                               \
    int pending, restore_status;                                                \
    size_t index;                                                               \
    int saved_errno = errno;                                                    \
    if (!flags || operation < GX_LN || operation > GX_POWER ||                   \
        (count && (!left || !output || (operation == GX_POWER && !right)))) {     \
        return GX_DECLARATION;                                                  \
    }                                                                           \
    *flags = 0;                                                                 \
    if (feholdexcept(&saved) != 0) {                                             \
        errno = saved_errno;                                                    \
        return GX_SAVE_ENV;                                                     \
    }                                                                           \
    for (index = 0; index < count; ++index) {                                     \
        output[index] = evaluate_##SUFFIX(                                       \
            operation, left[index], operation == GX_POWER ? right[index] : 0     \
        );                                                                      \
    }                                                                           \
    pending = fetestexcept(FE_ALL_EXCEPT);                                        \
    restore_status = fesetenv(&saved);                                           \
    errno = saved_errno;                                                        \
    *flags = status_bits(pending);                                               \
    return restore_status == 0 ? GX_OK : GX_RESTORE_ENV;                          \
}

DEFINE_BATCH(f64, double)
DEFINE_BATCH(f32, float)
