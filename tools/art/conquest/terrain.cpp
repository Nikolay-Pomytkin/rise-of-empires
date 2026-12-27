// Bake the strategic board from Mapzen Terrarium heights and the playable
// province rings. No elevation, tile requests or coastline tracing at runtime.
#include <algorithm>
#include <cmath>
#include <cstdio>
#include <fstream>
#include <png.h>
#include <string>
#include <vector>
#include <webp/encode.h>
using namespace std;
constexpr int W = 4096, H = 1741;
constexpr float scale = W / 1440.f, vscale = H / 612.f;
constexpr int samples = 4, full = samples * samples;
static float dem[8192][8192], a[H][W], dist[H][W];
static unsigned char land[H][W], pix[H][W][3];
inline float sat(float x) { return clamp(x, 0.f, 1.f); }
inline float smooth(float a, float b, float t) {
  t = sat((t - a) / (b - a));
  return t * t * (3 - 2 * t);
}
struct Col {
  float r, g, b;
  Col operator*(float f) const { return {r * f, g * f, b * f}; }
  Col operator+(Col c) const { return {r + c.r, g + c.g, b + c.b}; }
};
template <typename T> T mix(T a, T b, float f) { return a * (1 - f) + b * f; }
float rand2(int x, int y) {
  unsigned h = (unsigned)x * 59345417u + (unsigned)y * 412739u;
  h = (h ^ (h >> 16)) * 0x7feb352du;
  h = (h ^ (h >> 15)) * 0x846ca68bu;
  return ((h ^ (h >> 16)) & 65535) / 32768.f - 1;
}
float n(float x, float y) {
  int i = floor(x), j = floor(y);
  return mix(mix(rand2(i, j), rand2(i + 1, j), smooth(0, 1, x - i)),
             mix(rand2(i, j + 1), rand2(i + 1, j + 1), smooth(0, 1, x - i)),
             smooth(0, 1, y - j));
}
float cloud(float x, float y) {
  return n(x, y) * .55 + n(x * 2 - y, x + 2 * y) * .31 +
         n(3 * x + 4 * y, 3 * y - 4 * x) * .18 + n(10 * x, 10 * y) * .09;
}
float get(int x, int y) { return a[clamp(y, 0, H - 1)][clamp(x, 0, W - 1)]; }
void field() {
  for (int y = 0; y < 32; ++y)
    for (int x = 0; x < 32; ++x) {
      png_image im{};
      im.version = PNG_IMAGE_VERSION;
      char name[64];
      snprintf(name, sizeof(name), "tiles/%d_%d.png", x, y);
      if (!png_image_begin_read_from_file(&im, name) || im.width != 256 ||
          im.height != 256)
        exit(1);
      im.format = PNG_FORMAT_RGB;
      unsigned char z[256][256][3];
      if (!png_image_finish_read(&im, nullptr, z, 0, nullptr))
        exit(2);
      for (int i = 0; i < 256; i++)
        for (int j = 0; j < 256; j++) {
          auto p = z[i][j];
          dem[y * 256 + i][x * 256 + j] =
              max(0.f, p[0] * 256 + p[1] + p[2] / 256.f - 32768);
        }
      png_image_free(&im);
    }
  ifstream data("geo.dat");
  if (!data)
    exit(3);
  // Integrate 4 x 4 samples at the shore. The same half-open scanline
  // convention on every island makes a shared edge count exactly once.
  int cnt;
  while (data >> cnt) {
    vector<pair<float, float>> p(cnt);
    float y0 = H * samples, y1 = 0;
    for (auto &[x, y] : p) {
      data >> x >> y;
      x = x * scale * samples - .5;
      y = y * vscale * samples - .5;
      y0 = min(y0, y);
      y1 = max(y1, y);
    }
    for (int i = max(0, (int)ceil(y0)); i <= min(H * samples - 1, (int)y1); i++) {
      vector<float> cross;
      for (int j = 0, k = cnt - 1; j < cnt; k = j++) {
        auto [x, y] = p[j];
        auto [u, v] = p[k];
        if ((y > i) != (v > i)) {
          if (y > v) {
            swap(x, u);
            swap(y, v);
          }
          cross.push_back(x + (i - y) * (u - x) / (v - y));
        }
      }
      sort(cross.begin(), cross.end());
      for (size_t j = 1; j < cross.size(); j += 2)
        for (int q = max(0, (int)ceil(cross[j - 1]));
             q < min(W * samples, (int)ceil(cross[j])); q++)
          ++land[i / samples][q / samples];
    }
  }
  for (int y = 0; y < H; y++) {
    // Invert the Natural Earth I projection in provinces.py once per row.
    // Using a different projection here shifts the mountains under the sea.
    const double dy0 = (356. - (y + .5) / vscale) / 257.;
    double lo = -M_PI / 2, hi = M_PI / 2;
    for (int step = 0; step < 32; ++step) {
      double v = (lo + hi) / 2, t = v * v;
      double north = v * (1.007226 + .015085 * t + t * t * t *
                           (-.044475 + t * (.028874 - .005916 * t)));
      if (north < dy0)
        lo = v;
      else
        hi = v;
    }
    double lat = (lo + hi) / 2, t = lat * lat;
    double width = 257. * (.8707 - .131979 * t + t * t *
                          (-.013791 + t * t * t * (.003971 - .001529 * t)));
    float dy = clamp((1 - asinh(tan(lat)) / M_PI) * 4096 - .5, 0., 8190.);
    for (int x = 0; x < W; x++) {
      double lon = ((x + .5) / scale - 720.) / width * 180. / M_PI;
      float dx = clamp((lon / 360 + 0.5) * 8192 - .5, 0., 8190.);
      int i = dx, j = dy;
      float z = mix(mix(dem[j][i], dem[j][i + 1], dx - i),
                    mix(dem[j + 1][i], dem[j + 1][i + 1], dx - i), dy - j);
      a[y][x] = z;
      if (land[y][x] > full)
        exit(5); // Overlapping provinces.
      dist[y][x] = land[y][x] && land[y][x] < full
                       ? abs(float(land[y][x]) / full - .5f)
                       : 1000.f;
    }
  }
  for (int s : {1, -1})
    for (int y = s == 1 ? 1 : H - 2; y >= 0 && y < H; y += s)
      for (int x = s == 1 ? 1 : W - 2; x > 0 && x < W - 1; x += s) {
        auto d = [&](int X, int Y, float step) {
          return (land[y][x] >= full / 2) != (land[Y][X] >= full / 2)
                     ? step * .5f
                     : dist[Y][X] + step;
        };
        dist[y][x] = min({dist[y][x], d(x - s, y, 1), d(x, y - s, 1),
                          d(x - s, y - s, 1.4142), d(x + s, y - s, 1.4142)});
      }
}
void paint() {
  for (int y = 0; y < H; y++)
    for (int x = 0; x < W; x++) {
      float xi = x / scale, yi = y / vscale;
      float m = cloud(x * .007, y * .007), f = cloud(x * .051, y * .051),
            f2 = cloud(x * .112 + 172, y * .1);
      float paper = rand2(x, y) * .033 + f2 * .05 + f * .047 + m * .078,
            d = dist[y][x];
      Col c{};
      if (land[y][x]) {
        float z = a[y][x];
        auto slope = [&](int r) {
          return (get(x + r, y) - get(x - r, y)) * .82 +
                 (get(x, y + r) - get(x, y - r)) * .57;
        };
        float light =
            tanh(slope(1) * .0011 + slope(3) * .00042 + slope(7) * .00021);
        float hills = smooth(60, 1200, z + f * 170);
        // Broad climate washes keep the high plateaux, deserts and forest
        // belts distinct even before the political overlay.
        float high = smooth(1400, 3200, z + f * 240);
        auto belt = [&](float cx, float cy, float w, float h) {
          float u = (xi - cx) / w, v = (yi - cy) / h;
          return smooth(1.15, .65, u * u + v * v + .35 * m + .09 * f);
        };
        float arid = max({belt(791, 247, 210, 61), belt(1223, 467, 76, 52),
                          belt(808, 457, 33, 45), belt(353, 212, 42, 48),
                          belt(1015, 167, 90, 32)});
        float ice = smooth(76, 17, yi + m * 21);
        float forest =
            smooth(-.06, .27,
                   cloud(x * .011 - 57, y * .011) + .35 * f + .19 * f2) *
            (1 - arid) * (1 - high);
        c = mix(Col{152, 162, 109}, Col{206, 180, 117},
                sat(.36 + m * .9 + f * .35));
        c = mix(c, Col{67, 110, 76}, forest * .84f);
        c = mix(c, Col{112, 116, 82}, hills * .7f);
        c = mix(c, Col{212, 171, 107}, arid * .97f);
        c = mix(c, Col{149, 139, 120},
                smooth(700, 1730, z + f * 280) * (.93f - arid * .73f));
        c = mix(c, Col{246, 241, 214}, max(high, ice));
        float shadow = max(
            0.f, (max(get(x - 4, y - 3), get(x - 10, y - 6)) - z) * .00072f);
        c = c * (1 + paper + light * (.35f + hills * .1f) +
                 forest * (f2 * .23 + n(x * .35, y * .35) * .09) -
                 min(.25f, shadow * .26f));
        c = mix(c, Col{235, 214, 163}, .55 * exp(-d / 4));
      }
      if (land[y][x] < full) {
        Col shore = c;
        float sea = exp(-d / 19), threads = n(x * .05, y * .73 + 4 * f) * .023;

        c = mix(Col{25, 70, 92}, Col{44, 121, 143},
                sat(.13 + .8 * sea + .66 * m + .35 * f));
        c = mix(c, Col{84, 165, 171}, .87 * exp(-d / 6));
        c = mix(c, Col{218, 218, 174}, .6 * exp(-d / 1.25));
        c = mix(c * (1 + paper * .86 + threads), shore, float(land[y][x]) / full);
      }
      auto u = [](float f) { return (unsigned char)clamp(f, 0.f, 255.f); };
      pix[y][x][0] = u(c.r);
      pix[y][x][1] = u(c.g);
      pix[y][x][2] = u(c.b);
    }
  unsigned char *encoded = nullptr;
  size_t count = WebPEncodeRGB(&pix[0][0][0], W, H, W * 3, 89, &encoded);
  FILE *out = fopen("relief.webp", "wb");
  if (!out || !count || fwrite(encoded, 1, count, out) != count)
    exit(4);
  fclose(out);
  WebPFree(encoded);
}
int main() {
  field();
  paint();
}
