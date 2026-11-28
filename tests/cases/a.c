int g = 5;
int arr[10];
int fib(int n) { if (n < 2) return n; return fib(n-1) + fib(n-2); }
int sum(int a, int b, int c) { return a*100 + b*10 + c; }
void hello() { prints("hi\n"); }
int main() {
    int x = 3, y;
    y = x++ + ++x;          /* 3 + 5 = 8, x=5 */
    print(y); print(x);
    for (int i = 0; i < 10; i++) arr[i] = i * i;
    int t = 0;
    for (int i = 0; i < 10; i++) { if (i == 7) break; if (i % 2) continue; t += arr[i]; }
    print(t);                /* 0+4+16+36 = 56 */
    print(fib(15));          /* 610 */
    print(sum(1,2,3));       /* 123 */
    print(-7 / 2); print(-7 % 3); print(g * 2);
    print(1 && 0); print(0 || 5 > 3); print(!0);
    int a[3]; a[0]=1; a[1]=a[0]+1; a[2]=a[1]*3; print(a[2]);
    int k = 0; while (k < 3) { k += 1; } print(k);
    putchar('A'); putchar(10);
    hello();
    return 42;
}
