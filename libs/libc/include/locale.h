#ifndef NOVA_LOCALE_H
#define NOVA_LOCALE_H
#ifdef __cplusplus
extern "C" {
#endif
#define LC_CTYPE    0
#define LC_NUMERIC  1
#define LC_TIME     2
#define LC_COLLATE  3
#define LC_MONETARY 4
#define LC_MESSAGES 5
#define LC_ALL      6
struct lconv {
    char *decimal_point, *thousands_sep, *grouping, *int_curr_symbol, *currency_symbol, *mon_decimal_point,
         *mon_thousands_sep, *mon_grouping, *positive_sign, *negative_sign;
    char int_frac_digits, frac_digits, p_cs_precedes, p_sep_by_space, n_cs_precedes, n_sep_by_space, p_sign_posn, n_sign_posn;
};
char *setlocale(int category, const char *locale);   /* only "C" / "POSIX" / "" / NULL succeed; always returns "C" */
struct lconv *localeconv(void);
#ifdef __cplusplus
}
#endif
#endif
