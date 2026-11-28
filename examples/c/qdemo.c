/* Compiled ON Nova by the ported Quine compiler: apps/q/qcc qdemo.c -o qdemo.efi */
int square(int n) { return n * n; }

int main() {
  int i;
  printf("Hello, this program was compiled on Nova by Quine!\n");
  for (i = 1; i <= 5; i = i + 1) printf("  %d squared = %d\n", i, square(i));
  return 7;
}
