int printf(char *fmt, ...);
void *calloc(long n, long m);
int main() {
  int n = 2000;
  char *sieve = calloc(1, n + 1);
  int i; int j; int count = 0;
  for (i = 2; i <= n; i++) {
    if (!sieve[i]) {
      count++;
      if (count <= 15) printf("%d ", i);
      for (j = i * 2; j <= n; j += i) sieve[j] = 1;
    }
  }
  printf("\n%d primes up to %d\n", count, n);
  return 0;
}
