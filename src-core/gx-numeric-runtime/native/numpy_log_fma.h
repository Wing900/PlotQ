/* Scalar-lane expression of NumPy 2.5.4's AVX2/FMA binary32 logarithm.
 * Polynomial coefficients and evaluation order derive from:
 * numpy/_core/src/umath/{loops_exponent_log.dispatch.c.src,npy_simd_data.h}.
 * BSD-3-Clause; see NUMPY-LICENSE.txt. Every input is evaluated once.
 * This source-mode is explicit and is never used for half or double loops. */
#ifndef GX_NUMPY_LOG_FMA_H
#define GX_NUMPY_LOG_FMA_H
#include <string.h>

static float gx_float_from_bits(uint32_t bits) {
    float result;
    memcpy(&result, &bits, sizeof(result));
    return result;
}

static float gx_numpy_log_fma(float value) {
    uint32_t bits, absolute, fraction;
    int exponent;
    float mantissa, x, numerator, denominator;
    memcpy(&bits, &value, sizeof(bits));
    absolute = bits & UINT32_C(0x7fffffff);
    if (absolute > UINT32_C(0x7f800000)) {
        if (!(absolute & UINT32_C(0x00400000))) feraiseexcept(FE_INVALID);
        return gx_float_from_bits(UINT32_C(0x7fc00000));
    }
    if (absolute == 0) {
        feraiseexcept(FE_DIVBYZERO);
        return gx_float_from_bits(UINT32_C(0xff800000));
    }
    if (bits & UINT32_C(0x80000000)) {
        feraiseexcept(FE_INVALID);
        return gx_float_from_bits(UINT32_C(0xffc00000));
    }
    if (absolute == UINT32_C(0x7f800000)) return value;
    fraction = bits & UINT32_C(0x007fffff);
    exponent = (int)(bits >> 23) - 126;
    if ((bits >> 23) == 0) {
        exponent = -125;
        while (!(fraction & UINT32_C(0x00800000))) {
            fraction <<= 1;
            --exponent;
        }
    }
    mantissa = gx_float_from_bits(UINT32_C(0x3f000000) | (fraction & UINT32_C(0x007fffff)));
    if (mantissa <= gx_float_from_bits(UINT32_C(0x3f3504f3))) {
        mantissa = mantissa + mantissa;
        --exponent;
    }
    x = mantissa - 1.0f;
    numerator = fmaf(2.589979117907922693523e-02f, x, 3.808837741388407920751e-01f);
    numerator = fmaf(numerator, x, 1.480000633576506585156e+00f);
    numerator = fmaf(numerator, x, 2.112677543073053063722e+00f);
    numerator = fmaf(numerator, x, 9.999999999999998702752e-01f);
    numerator = fmaf(numerator, x, 0.0f);
    denominator = fmaf(5.875095403124574342950e-03f, x, 1.546476374983906719538e-01f);
    denominator = fmaf(denominator, x, 9.864942958519418960339e-01f);
    denominator = fmaf(denominator, x, 2.453006071784736363091e+00f);
    denominator = fmaf(denominator, x, 2.612677543073109236779e+00f);
    denominator = fmaf(denominator, x, 1.0f);
    return fmaf((float)exponent, gx_float_from_bits(UINT32_C(0x3f317218)), numerator / denominator);
}
#endif
