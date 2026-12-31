// Render miniature tokens with Rise of Empires base / team layers.
#include <algorithm>
#include <cmath>
#include <cstdio>
#include <png.h>
#include <string>
#include <vector>
#include <webp/encode.h>
using namespace std;
const string root = "../../client/assets/sprites/";
struct Atlas {
  int w, h;
  vector<unsigned char> p;
  Atlas(string f) {
    png_image a{};
    a.version = PNG_IMAGE_VERSION;
    if (!png_image_begin_read_from_file(&a, (root + f + ".png").c_str())) {
      puts(f.c_str());
      exit(1);
    }
    a.format = PNG_FORMAT_RGBA;
    p.resize(PNG_IMAGE_SIZE(a));
    w = a.width;
    h = a.height;
    if (!png_image_finish_read(&a, nullptr, p.data(), 0, nullptr))
      exit(1);
    png_image_free(&a);
  }
};
// Four columns. Normalize the nontransparent bounds of the first idle
// pose so that a rider, a ship and a capital all use the same UV layout.
constexpr int side = 192, width = 4 * side;
unsigned char sheet[width][width][4];
void draw(int slot, string path, int heading = 0, int frames = 1, int columns = 1) {
  Atlas a(path + "_base"), t(path + "_team");
  if (a.w != t.w || a.h != t.h)
    exit(1);
  int rows = frames == 1 ? 1 : 8 * frames / columns;
  if (a.w % columns || a.h % rows)
    exit(1);
  int X = a.w / columns, Y = a.h / rows;
  int left = heading * frames % columns * X;
  int top = heading * frames / columns * Y;
  int x0 = X, x1 = 0, y0 = Y, y1 = 0;
  for (int y = 0; y < Y; y++)
    for (int x = 0; x < X; x++) {
      int k = ((y + top) * a.w + x + left) * 4;
      if (max(a.p[k + 3], t.p[k + 3]) < 32)
        continue;
      x0 = min(x0, x);
      x1 = max(x1, x);
      y0 = min(y0, y);
      y1 = max(y1, y);
    }
  if (x0 > x1 || y0 > y1)
    exit(1);
  float scale = max(x1 - x0 + 1, y1 - y0 + 1) / float(side - 6);
  for (int y = 0; y < side; y++)
    for (int x = 0; x < side; x++) {
      float col[4] = {};
      for (int i = 0; i < 4; i++)
        for (int j = 0; j < 4; j++) {
          int u = floor((x + (i + .5) * .25 - side / 2) * scale +
                        (x0 + x1 + 1) * .5);
          int v = floor((y + (j + .5) * .25 - side / 2) * scale +
                        (y0 + y1 + 1) * .5);
          if (u < 0 || u >= X || v < 0 || v >= Y)
            continue;
          u += left;
          v += top;
          int k = (v * a.w + u) * 4;
          auto b = a.p.data() + k;
          auto m = t.p.data() + k;
          float al = b[3] / 255.f, ma = m[3] / 255.f,
                alpha = al + ma * (1 - al);
          for (int q = 0; q < 3; q++) {
            float tint = q == 0 ? .88f : q == 1 ? .75f : .51f;
            col[q] +=
                b[q] * al * (1 - ma) + min(255.f, m[q] * tint * 1.22f) * ma;
          }
          col[3] += alpha;
        }
      auto dst = sheet[(slot / 4) * side + y][(slot % 4) * side + x];
      if (col[3] > 0)
        for (int i = 0; i < 3; i++)
          dst[i] = clamp(roundf(col[i] / col[3]), 0.f, 255.f);
      dst[3] = round(255 * col[3] / 16);
    }
}
int main() {
  for (int i = 0; i < 3; i++) {
    string town = "buildings/town_center";
    string culture = i == 0 ? "" : i == 1 ? "_mediterranean" : "_asian";
    draw(i, town + culture + "_ancient");
    draw(i + 4, town + "_large" + culture);
  }
  draw(3, "buildings/castle");
  draw(7, "units/warship_ancient_idle", 4, 18, 12);
  draw(8, "buildings/town_center_major_industrial");
  draw(9, "buildings/town_center_major_modern");
  draw(10, "buildings/castle_industrial");
  draw(11, "buildings/castle_modern");
  draw(12, "units/cavalry_ancient_idle", 6, 12, 8);
  draw(13, "units/cavalry_idle", 6, 12, 8);
  draw(14, "units/cavalry_industrial_idle", 6, 12, 8);
  draw(15, "units/cavalry_modern_idle", 6, 12, 8);
  unsigned char *p = nullptr;
  auto bytes = WebPEncodeRGBA(&sheet[0][0][0], width, width, width * 4, 94, &p);
  FILE *f = fopen("pieces.webp", "wb");
  if (!f || !bytes || fwrite(p, 1, bytes, f) != bytes)
    exit(1);
  fclose(f);
  WebPFree(p);
}
