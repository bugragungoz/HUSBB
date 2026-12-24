/* A VISA library with one DSO2D15 on it, for tests/usb.rs: it answers with packets recorded from
   the real scope and remembers what it is told. The file named by FAKE_VISA_CTL says what goes
   wrong at the moment:
     ok               nothing
     unplugged        the scope is gone
     garbage <text>   queries with <text> in them get an answer that is no number
     silent <text>    queries with <text> in them get none */
#include <ctype.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

#define TIMEOUT ((int)0xBFFF0015u)
#define NOT_FOUND ((int)0xBFFF0011u)
#define IO_ERROR ((int)0xBFFF003Eu)
#define NAME "USB0::0x049F::0x505E::CN0000000000000::0::INSTR"

static struct { char key[64], value[64]; } kept[128];
static int n_kept, packet, waiting;
static char asked[256];

static int wrong(const char *what, char *text) {
    char line[128] = "";
    FILE *f = fopen(getenv("FAKE_VISA_CTL"), "r");
    if (f) { if (!fgets(line, sizeof line, f)) line[0] = 0; fclose(f); }
    line[strcspn(line, "\r\n")] = 0;
    size_t n = strlen(what);
    if (strncmp(line, what, n)) return 0;
    if (text) strcpy(text, line[n] ? line + n + 1 : "");
    return 1;
}
static void put(const char *key, const char *value) {
    int i = 0;
    while (i < n_kept && strcasecmp(kept[i].key, key)) i++;
    if (i == n_kept) { if (n_kept == 128) return; n_kept++; strncpy(kept[i].key, key, 63); }
    strncpy(kept[i].value, value, 63);
}
static unsigned file(const char *name, unsigned char *to, unsigned max) {
    char path[1024];
    snprintf(path, sizeof path, "%s/%s", getenv("FAKE_VISA_DATA"), name);
    FILE *f = fopen(path, "rb");
    if (!f) return 0;
    unsigned n = fread(to, 1, max, f);
    fclose(f);
    return n;
}

int viOpenDefaultRM(unsigned *s) {
    *s = 1;
    put(":TIMebase:SCALe", "2.000000e-04"); put(":WAVeform:XINCrement", "8e-07"); put(":WAVeform:XORigin", "0.00154");
    put(":TRIGger:EDGe:SOURce", "CHANnel2"); put(":TRIGger:EDGe:LEVel", "2.400000e+00"); put(":TRIGger:EDGe:SLOPe", "RISIng");
    put(":TRIGger:SWEep", "AUTO"); put(":TRIGger:MODE", "EDGE"); put(":CHANnel1:PROBe", "1.000e+01"); put(":CHANnel2:PROBe", "1.000e+01");
    put(":CHANnel1:COUPling", "DC"); put(":CHANnel2:COUPling", "DC");
    put("*IDN", "undefined, DSO2D15, CN0000000000000, 3.0.1(250418.00)");
    put(":DDS:SETUp:ALL", "0;SINE;1000;1;0;50;0;AM;SINE;100;50;0;N_CYCLE;1;INT;POSITIVE;POSITIVE;");
    return 0;
}
int viFindRsrc(unsigned s, const char *expr, unsigned *list, unsigned *count, char *desc) {
    (void)s; (void)expr;
    if (wrong("unplugged", 0)) return NOT_FOUND;
    *list = 7; *count = 1; strcpy(desc, NAME);
    return 0;
}
int viFindNext(unsigned list, char *desc) { (void)list; (void)desc; return NOT_FOUND; }
int viOpen(unsigned s, const char *name, unsigned a, unsigned b, unsigned *vi) {
    (void)s; (void)name; (void)a; (void)b;
    if (wrong("unplugged", 0)) return NOT_FOUND;
    *vi = 2; packet = 0; waiting = 0;
    return 0;
}
int viClose(unsigned o) { (void)o; return 0; }
int viClear(unsigned s) { (void)s; waiting = 0; return wrong("unplugged", 0) ? IO_ERROR : 0; }
int viSetAttribute(unsigned o, unsigned a, unsigned long long v) { (void)o; (void)a; (void)v; return 0; }
int viStatusDesc(unsigned o, int st, char *desc) { (void)o; snprintf(desc, 256, "error %08x", (unsigned)st); return 0; }
int viWrite(unsigned s, const unsigned char *b, unsigned n, unsigned *done) {
    (void)s; *done = 0;
    if (wrong("unplugged", 0)) return IO_ERROR;
    char text[256] = "";
    memcpy(text, b, n < 255 ? n : 255);
    text[strcspn(text, "\r\n")] = 0;
    char *value = strchr(text, ' ');
    if (strchr(text, '?')) { strcpy(asked, text); waiting = 1; }
    else if (value) { *value = 0; put(text, value + 1); }
    *done = n;
    return 0;
}
int viRead(unsigned s, unsigned char *b, unsigned n, unsigned *got) {
    (void)s; *got = 0;
    char text[128];
    if (wrong("unplugged", 0)) return IO_ERROR;
    usleep(4000);
    if (!waiting || (wrong("silent", text) && strstr(asked, text))) return TIMEOUT;
    waiting = 0;
    if (strstr(asked, "DATA:DISP?")) {
        static const char *names[] = { "disp_both_0.bin", "disp_both_1.bin", "disp_both_2.bin" };
        *got = file(names[packet], b, n);
        /* a live signal: no two records are the same */
        if (packet == 1 && *got > 30) b[29 + rand() % (*got - 29)] ^= 1;
        packet = (packet + 1) % 3;
        return 0;
    }
    asked[strcspn(asked, "?")] = 0;
    const char *answer = "0";
    for (int i = 0; i < n_kept; i++) if (!strcasecmp(kept[i].key, asked)) answer = kept[i].value;
    if (wrong("garbage", text) && strstr(asked, text)) answer = "\xff?";
    *got = snprintf((char *)b, n, "%s\n", answer);
    return 0;
}
