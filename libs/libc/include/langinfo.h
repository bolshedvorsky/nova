#ifndef NOVA_LANGINFO_H
#define NOVA_LANGINFO_H
#ifdef __cplusplus
extern "C" {
#endif
typedef int nl_item;
#define CODESET   0
#define RADIXCHAR 1
#define THOUSEP   2
#define D_T_FMT   3
#define D_FMT     4
#define T_FMT     5
#define T_FMT_AMPM 6
#define AM_STR    7
#define PM_STR    8
#define DAY_1  10   /* DAY_1..DAY_7: Sunday..Saturday */
#define ABDAY_1 20
#define MON_1  30   /* MON_1..MON_12 */
#define ABMON_1 50
#define YESEXPR 70
#define NOEXPR  71
char *nl_langinfo(nl_item item);                    /* the "C" locale; CODESET is "ANSI_X3.4-1968" */
#ifdef __cplusplus
}
#endif
#endif
