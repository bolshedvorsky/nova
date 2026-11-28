int printf(char *fmt, ...);
int sprintf(char *buf, char *fmt, ...);
long strlen(char *s);
int main() {
  char buf[64];
  printf("[%5d][%-5d][%05d][%x][%X][%o][%c][%s][%10s][%-6s][%.3s]\n", 42, 42, 42, 255, 255, 8, 'z', "str", "right", "left", "truncated");
  printf("[%d][%ld][%lx][%%]\n", -17, 123456789012, 0x123456789ab);
  printf("[%ld][%lx]\n", -5, -1);
  sprintf(buf, "%d-%s", 7, "seven");
  printf("%s %ld\n", buf, strlen(buf));
  return 3;
}
