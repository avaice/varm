// platforms/ios/src/lib.rs の関数
#include <stdbool.h>
#include <stdint.h>

typedef struct Ios Ios;

// 1 枚ごとに渡す操作。位置と動きは画面の画素
typedef struct {
    float move_x, move_y; // 右と前が正。-1〜1
    float look_x, look_y; // 前の枚から指が動いた量。右と下が正
    bool fire, aim, jump, reload, act, walk, run, smoke, flash, board;
    bool drop, pause; // この枚で押した
    int32_t weapon;   // この枚で押した武器の番号 1〜4。なければ 0
    bool active;      // アプリが前面にある
    bool pointing;    // メニューで指が触れている
    float x, y;
    bool tap; // メニューをこの枚で押した
    int32_t wheel;
} Touch;

Ios *varm_open(const char *root, const char *save, void *layer, uint32_t width, uint32_t height, bool japanese);
const char *varm_error(void);
typedef struct {
    uint8_t shot;
    bool hit, head, kill, ace, blast, flash, magazine_out, magazine_in, bolt, objective;
    uint8_t rank_tick;
    bool gained, promoted, lost;
} Haptics;
bool varm_haptics_enabled(const Ios *ios);
Haptics varm_haptics(Ios *ios);
bool varm_aiming(const Ios *ios);
int32_t varm_weapon(Ios *ios); // 持っている武器の番号 1〜4。なければ 0
bool varm_running(Ios *ios);   // 速く走っている
int32_t varm_act(Ios *ios);    // act でできること。1 設置、2 解除、3 早送り。今はできない設置と解除は負
bool varm_arrange(Ios *ios);   // 設定でボタンの配置を変えたいと押された
void varm_frame(Ios *ios, const Touch *touch, uint32_t width, uint32_t height, uint32_t left, uint32_t right,
                float hole_left, float hole_top, float hole_right, float hole_bottom, float seconds);
