char buf[32];
char *greeting = "Hello";
int swap(int *a, int *b) { int t = *a; *a = *b; *b = t; return 0; }
int main() {
    int x = 1, y = 2;
    swap(&x, &y); print(x); print(y);          /* 2 1 */
    prints(greeting); putchar(32); prints("world\n");
    print(strlen("abcdef"));                   /* 6 */
    strcpy(buf, "copy"); strcat(buf, "-me"); puts(buf);
    print(strcmp("a", "b") < 0);               /* 1 */
    print(atoi("-123") + 1);                   /* -122 */
    int *p = &x; *p = 40; print(x);            /* 40 */
    int arr[3]; arr[0] = 5; arr[1] = 6; arr[2] = 7;
    int *q = arr; print(q[2]); print(*(q + 1)); /* 7 6 */
    char *s = "xyz"; while (*s) { putchar(*s); s++; } putchar(10);
    return max(3, 9);
}
