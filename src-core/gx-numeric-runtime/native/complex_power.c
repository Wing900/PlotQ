/* NumPy 2.5.4 npy_cpow source order, with its system-cpow branch.
 * Pinned source: a3d0ef1df045b858e68115001fdabc930bb3b68c,
 * numpy/_core/src/npymath/npy_math_complex.c.src.
 * See LICENSE-numpy-complex.txt and NUMPY-LICENSE.txt for retained notices.
 * This operation evaluates once inside the shared environment scope.
 */
#include <complex.h>
#include <math.h>
#include <stddef.h>
#include <stdint.h>
#include <string.h>
#include "scope.h"

#ifdef _MSC_VER
#define GX_C64 _Dcomplex
#define GX_C32 _Fcomplex
#define GX_PACK64(r,i) _Cbuild(r,i)
#define GX_PACK32(r,i) _FCbuild(r,i)
#else
#define GX_C64 double complex
#define GX_C32 float complex
#define GX_PACK64(r,i) CMPLX(r,i)
#define GX_PACK32(r,i) CMPLXF(r,i)
#endif

static double gx_positive_nan64(void) {
    uint64_t bits = UINT64_C(0x7ff8000000000000);
    double result; memcpy(&result,&bits,sizeof result); return result;
}
static float gx_positive_nan32(void) {
    uint32_t bits = UINT32_C(0x7fc00000);
    float result; memcpy(&result,&bits,sizeof result); return result;
}

#define GX_POWER(SUFFIX,T,CTYPE,PACK,REAL,IMAG,ABS,POW,NAN_VALUE) \
typedef struct { T real, imaginary; } gx_pair_##SUFFIX; \
static gx_pair_##SUFFIX gx_pair_make_##SUFFIX(T r,T i) { \
    gx_pair_##SUFFIX result={r,i}; return result; \
} \
static gx_pair_##SUFFIX gx_pair_mul_##SUFFIX(gx_pair_##SUFFIX a,gx_pair_##SUFFIX b) { \
    return gx_pair_make_##SUFFIX(a.real*b.real-a.imaginary*b.imaginary, \
                                a.real*b.imaginary+a.imaginary*b.real); \
} \
static gx_pair_##SUFFIX gx_pair_div_##SUFFIX(gx_pair_##SUFFIX a,gx_pair_##SUFFIX b) { \
    T ar=ABS(b.real), ai=ABS(b.imaginary); \
    if (ar>=ai) { \
        if (ar==0 && ai==0) return gx_pair_make_##SUFFIX(a.real/ar,a.imaginary/ai); \
        T ratio=b.imaginary/b.real; \
        T scale=(T)1/(b.real+b.imaginary*ratio); \
        return gx_pair_make_##SUFFIX((a.real+a.imaginary*ratio)*scale,(a.imaginary-a.real*ratio)*scale); \
    } else { \
        T ratio=b.real/b.imaginary; \
        T scale=(T)1/(b.imaginary+b.real*ratio); \
        return gx_pair_make_##SUFFIX((a.real*ratio+a.imaginary)*scale,(a.imaginary*ratio-a.real)*scale); \
    } \
} \
static gx_pair_##SUFFIX gx_source_power_##SUFFIX(gx_pair_##SUFFIX a,gx_pair_##SUFFIX b) { \
    if (b.real==0 && b.imaginary==0) return gx_pair_make_##SUFFIX(1,0); \
    if (a.real==0 && a.imaginary==0) { \
        if (b.real>0) return gx_pair_make_##SUFFIX(0,0); \
        volatile T invalid=(T)INFINITY; invalid-=(T)INFINITY; \
        (void)invalid; \
        return gx_pair_make_##SUFFIX(NAN_VALUE(),NAN_VALUE()); \
    } \
    if (b.imaginary==0 && b.real>-100 && b.real<100) { \
        intptr_t n=(intptr_t)b.real; \
        if ((T)n==b.real) { \
            if (n==1) return a; \
            if (n==2) return gx_pair_mul_##SUFFIX(a,a); \
            if (n==3) return gx_pair_mul_##SUFFIX(a,gx_pair_mul_##SUFFIX(a,a)); \
            gx_pair_##SUFFIX product=gx_pair_make_##SUFFIX(1,0), power=a; \
            intptr_t mask=1; \
            if (n<0) n=-n; \
            for (;;) { \
                if (n&mask) product=gx_pair_mul_##SUFFIX(product,power); \
                mask<<=1; \
                if (n<mask || mask<=0) break; \
                power=gx_pair_mul_##SUFFIX(power,power); \
            } \
            if (b.real<0) product=gx_pair_div_##SUFFIX(gx_pair_make_##SUFFIX(1,0),product); \
            return product; \
        } \
    } \
    CTYPE result=POW(PACK(a.real,a.imaginary),PACK(b.real,b.imaginary)); \
    return gx_pair_make_##SUFFIX(REAL(result),IMAG(result)); \
} \
int gx_complex_power_##SUFFIX(const T (*input)[2], const T (*exponent)[2], size_t count, \
                              T (*output)[2], uint32_t *flags) { \
    if (!flags || (count && (!input || !exponent || !output))) return GX_DECLARATION; \
    gx_scope scope; int code=gx_scope_begin(&scope); \
    if (code!=GX_OK) return code; \
    for (size_t i=0;i<count;++i) { \
        gx_pair_##SUFFIX value=gx_source_power_##SUFFIX(gx_pair_make_##SUFFIX(input[i][0],input[i][1]), \
                                                       gx_pair_make_##SUFFIX(exponent[i][0],exponent[i][1])); \
        output[i][0]=value.real; output[i][1]=value.imaginary; \
    } \
    return gx_scope_finish(&scope,flags); \
}

GX_POWER(f64,double,GX_C64,GX_PACK64,creal,cimag,fabs,cpow,gx_positive_nan64)
GX_POWER(f32,float,GX_C32,GX_PACK32,crealf,cimagf,fabsf,cpowf,gx_positive_nan32)
#undef GX_POWER
