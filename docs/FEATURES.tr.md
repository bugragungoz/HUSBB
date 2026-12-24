# HUSBB'nin yaptığı her şey

[English](FEATURES.md) · nasıl kullanılır: [kullanım kılavuzu](MANUAL.tr.md)

**Osiloskop**
- İki kanal canlı, osiloskobun kendi renkleriyle (CH1 sarı, CH2 yeşil); saniyede yaklaşık 1,5 yeni
  kayıt - DSO2D15'in USB üzerindeki kendi sınırı (her sorgu yaklaşık 0,2 s sürer). Hızlı ayar,
  osiloskobun ayarlarını yalnızca her 4. kayıtta geri okur: saniyede dörtte bir ile üçte bir
  arası daha fazla kayıt.
- Ekrandaki ölçek **yuvarlak değerler** gösterir (0 V, 1 V, 2 V...), her izin kendi renginde; izler
  ayrı bantlardaysa her birinin kendi ölçeği olur.
- **Live link anahtarı.** Kapalı: HUSBB hiçbir şey göndermez, DSO2D15 yaklaşık 5 saniye sonra tuş
  kilidini açar. Açık: HUSBB kontrolü yeniden alır.
- Osiloskobun USB üzerinden sunduğu her şey, her değişiklikten sonra geri okunarak: run / stop,
  single, auto setup; kanal açma/kapama, V/div, konum, **kuplaj (DC/AC/GND), prob (1x-1000x),
  20 MHz bant sınırı, ters çevirme**; time/div, **yatay konum, YT / XY / roll**; osiloskobun kendi
  **edinim tipi (normal, ortalama, tepe algılama, yüksek çözünürlük) ve bellek derinliği**.
- **Sekiz tetik tipi:** kenar, darbe genişliği, eğim, zaman aşımı, pencere, aralık, runt ve video;
  holdoff, gürültü bastırma ve zorla tetikleme; sinyalden hesaplanan %50 seviye düğmesi.
- **Ekranda, osiloskoptaki gibi:** kanal işaretini sürükleyerek izi kaydırın, **T** işaretiyle
  tetik seviyesini, **▼** ile tetik konumunu ayarlayın - iz imleci izler, ayar bırakınca
  osiloskoba gider; çift tıklama ortalar. **Sağ tık menüsü** imlecin altındaki izin ölçümünü
  ekler, imleçleri, dondurmayı, kopyalamayı ve dışa aktarmayı açar.
- **Osiloskobun kendi ekranı** görüntü olarak (`:DISPlay:DATA?`).

**Jeneratör (DSO2D15'teki "D")**
- Çıkış açma/kapama; sinüs, kare, rampa, üstel, gürültü, DC ve dört keyfi dalga yuvası; frekans,
  genlik, ofset ve doluluk; **AM / FM modülasyon** ve **burst**.
- **Dalga editörü:** hazır şekiller (sinc, Gauss, sönümlü sinüs, kardiyak, merdiven, ...), **formül**
  (`sin(2*pi*3*x) * exp(-2*x)`), **serbest çizim**, CSV / TXT / WAV / `.arb` dosyasından ya da
  yakalanan bir izden içe aktarma, `.arb` (osiloskobun kendi formatı) veya CSV olarak dışa aktarma ve
  **ARB1-ARB4'e yükleme** - Hantek'in WaveEditor'ü ile aynı protokol; o programdan ve firmware'den
  çıkarıldı.

**Bilgisayarda analiz**
- CH1, CH2 ve math için **spektrum (FFT)**: dikdörtgen, Hann, Hamming, Blackman-Harris ve flat-top
  pencereler, dBV ölçeği, doğrusal veya logaritmik frekans, ortalama veya tepe tutma, tepe listesi,
  **THD, THD+N, SFDR, SNR, SINAD ve ENOB**, dBc cinsinden harmonik seviyeleri ve **spektrogram**.
  Görünüm **sinyalin ilk on harmoniğiyle** açılır, onları tepe listesinde adlandırır ve frekans
  değişince izler; tüm aralık için çift tıklayın.
- **Enerji analizörlerindeki gibi çubuklarla harmonikler**: bir sinyalin kaçıncı harmonikten ne kadar
  içerdiği; 10'uncu, 25'inci ya da 50'nci harmoniğe kadar, yüzde, RMS ya da dB olarak, CH1, CH2 ve
  math yan yana, **THD** ile. Tam periyotlar üzerinden hesaplanır; bir kare dalga her zaman tabanında
  %33,3, %20,0, %14,3 verir. Bir harmoniğe tıklayınca ona kadarkilerin toplamı izin üstüne çizilir.
  Gerilim ve akım birlikte ölçülürken **her harmoniğin taşıdığı güç** de görünür.
- Dahili jeneratörle **frekans yanıtı (Bode diyagramı)**: her frekansta zaman tabanı ve V/div'i
  kendisi ayarlayan logaritmik sinüs taraması, iki kanalın ton fazörlerinden kazanç ve faz,
  çizimde gösterilen **-3 dB bant genişliği, faz ve kazanç payı**; PNG, SVG, PDF ya da CSV olarak
  kaydetme.
- **Akım ve güç:** şönt üzerinden ya da akım probuyla ölçen kanal her yerde **amper** gösterir; diğer
  kanalda gerilim varken HUSBB **aktif, görünür ve reaktif gücü, güç faktörünü ve cos φ'yi** ölçer.
- **Maske testi (geçti/kaldı):** bir izin etrafında tolerans bandı; her yeni kayıt banda göre
  denetlenir, banttan çıkan örnekler işaretlenir, geçti/kaldı sayaçları, hatada durdurup dondurma,
  maskeyi CSV olarak kaydetme ve yükleme.
- **Ölçüm limitleri:** tablodaki her ölçüm için alt ve üst limit; değerler yeşil ya da kırmızı
  görünür, hatalar ölçüm ve kayıt başına sayılır. Limit dışı bir kayıtta bip sesi (Windows),
  osiloskobu durdurup kaydı dondurma, kaydı CSV ve PNG olarak saklama ve hata günlüğüne yazma
  seçilebilir - gözetimsiz uzun testler için. PDF raporu GEÇTİ / KALDI bilgisini de içerir.
- **Math kanalı:** CH1 + CH2, CH1 - CH2, CH2 - CH1, CH1 × CH2, CH1 / CH2, ters çevirme, mutlak değer,
  türev, integral, faz kaydırmayan alçak geçiren filtre, AC bileşen - ve kendi birimiyle CH1, CH2 ve
  zamanın bir **formülü** (W cinsinden `ch1 * ch2`, şönt akımı için A cinsinden `ch2 / 0.1`, dB
  cinsinden `20 * log10(abs(ch2 / ch1))`; trigonometrik, üstel, yuvarlama ve min/max fonksiyonları).
- **Seri protokol çözme: UART** (baud hızı tespitiyle), **I2C**, **SPI**, **CAN** (standart ve
  genişletilmiş çerçeveler, bit doldurma, CRC ve ACK kontrolü, bit hızı tespiti), **LIN** (sync
  baytından bit hızı, kimlik paritesi, klasik ve gelişmiş checksum) ve **1-Wire** (reset ve
  presence, CRC'si kontrol edilen ROM komutları ve kodları, arama, overdrive; DS18B20 sıcaklık
  sensörünün scratchpad'i °C olarak okunur); izin altında ve CSV olarak kaydedilebilen bir liste
  halinde. Listedeki bir öğenin üzerine gelince ekranda gösterilir; tıklanınca kayıt tutulur ve
  ekran o öğeye yakınlaşır.
- CH1 → CH2 fazıyla **XY modu**; **ortalama** (2-256 kayıt) ve **zarf**, **persistence**, **gerilim
  histogramı**, **sin(x)/x**, iki **referans dalga**.
- Tekerlek ve fareyle **zoom ve kaydırma**; üstteki **şerit kaydın tamamını** ve ekranda hangi
  kısmının olduğunu gösterir, çerçevesi sürüklenerek kayıt boyunca gezilir.

**Ölçümler**
- İz başına 40 ölçüm - frekans, periyot, ±doluluk, ±genişlik, yükselme ve düşme süresi, **±eğim
  hızı (slew rate)**, tepe-tepe, maks, min, üst, taban, üst seviye (%90), orta, alt seviye (%10),
  genlik, ortalama, RMS, AC RMS, periyot ortalaması ve RMS'i, **alan ve periyot alanı**, aşım, ön
  aşım, **tepe faktörü**, **THD**, **maks ve min anı**, **burst genişliği**, **±darbe ve kenar
  sayısı**, dBV / dBu cinsinden RMS, 50 Ω'da dBm güç - ve CH1 → CH2 **gecikme ve faz**.
- **İstatistikli** tablo (değer, ortalama, min, maks, σ, sayı) ve her satırda küçük trend çizgisi;
  herhangi bir ölçümün **trend** grafiği; gerçek örneklere oturan **zaman ve gerilim imleçleri**;
  işaretçiler. Tablo (ya da tek satırı) hesap tablosuna **kopyalanır**: biçimli değerler ya da
  birimli düz sayılar olarak; satıra sağ tıklayınca trendi, sınırları ve silme gelir.
  Satırlar sürüklenerek istenen sıraya dizilir; Delete seçili satırı siler. Her ölçümün tek
  satırlık bir tanımı var: Measure sekmesinde adının üzerine gelin.
- **Kaydın bir bölümünü ölçme**: tüm kayıt, ekranda görünen bölüm (yakınlaştırarak) ya da iki
  zaman imleci arası; ölçülmeyen kısım soluk gösterilir. **Çevrim başına istatistik** açıkken
  periyot, frekans, darbe genişlikleri, doluluk oranı, yükselme ve düşme süresinde kayıttaki her
  çevrim ayrı sayılır; böylece min, maks ve σ çevrimden çevrime jitter'ı gösterir. İkisi de
  tablonun üstündeki düğmeden seçilir.
- **Değerin nereden geldiğini görme**: tablodaki bir ölçümün (ya da eklemeden önce ekran
  menüsündekinin) üzerine gelince ekran, ölçümün alındığı seviyeleri, kenarları ve aralıkları
  işaretler (yükselme süresinde %10 ve %90 seviyeleri ile kenar, bir periyot, kanallar arası
  gecikme) ve nasıl ölçüldüğünü bir satırda yazar. Satıra tıklayınca işaretler kalır; Esc kaldırır.
- **İzlere ad verme** (Vin, Vout, ...): ekranda işaretçinin yanında, tabloda, grafiklerde ve raporda
  görünür; dosyalar ve komutlar CH1, CH2 ve MATH adlarını korur.

**Grafikler** - kayıtları PC'de yakından incelemek için bir çalışma alanı
- Yan yana bir, iki veya dört grafik: **dalga şekli, spektrum, XY, histogram, ölçüm trendi ve
  bir ölçümün dağılımı**; her birinin kendi kaynakları ve ayarları var.
- **Araçlar:** tekerlekle zoom (x; Shift: y; Ctrl: ikisi), **kutu zoom**, kaydırma, zoom'u geri
  alma, sığdırma; doğrusal veya **logaritmik eksenler**; zaman veya frekans eksenleri grafikler
  arasında **bağlı**.
- **A ve B işaretçileri** ve aralarındaki canlı tablo: A ve B'deki değer, B - A, min, maks,
  ortalama, RMS, tepe-tepe, σ, Δt ve 1/Δt; grafiğe iğnelenen **notlar**; her izde imleç okuması.
- **Anlık görüntüler:** ekrandaki izleri saklayıp sonraki kayıtları onlarla (kesikli) karşılaştırma
  ya da bir CSV'yi iz olarak içe aktarma.
- Seçili grafiği ya da hepsini tek figür olarak **dışa aktarma**: **PNG** (4K'ya kadar), **SVG**
  (vektör), **PDF** veya **CSV**; koyu ya da açık (baskı için), başlık, tarih ve istatistik
  tablosuyla - işaretçiler, notlar ve zoom dahil ekrandaki gibi. Panoya **resim olarak kopyalama**.

**Raporlar için figürler** - Figure görünümü bir kaydı rapora konacak bir grafiğe dönüştürür
- **Send to figure** (ekran menüsü, Export menüsü) ekranda görüneni alır: izler, referanslar,
  zoom, imleçler, işaretler, o ana kadarki ortalama, en küçük ve en büyük değerleriyle ölçümler ve
  osiloskobun ayarları. Spektrum, **harmonikler**, **Lissajous (XY) eğrisi**, Bode çizimi ve Graphs
  görünümündeki her grafik de oraya gider. Bir CSV ya da TXT dosyası (dışa aktarma, kayıt, ölçüm
  logu, başka bir programın verisi) veya kaydedilmiş bir figür (`.husbbfig`) da aynı şekilde açılır.
- **Bitmiş figüre yeni veri** (U): ölçümü bir kez daha mı yaptınız? Yeni kayıt eskisinin yerine
  geçer; başlık, notlar, imleçler, adlar, renkler ve boyut kalır, ölçümler, uydurulan eğriler ve
  bulunan noktalar yeni veriyi izler.
- **Not ekleme**: yazı, ok, çizgi, kutu, elips ve vurgulanmış aralıklar; dalga biçiminin üzerine
  yerleştikleri için zoom yapınca onunla birlikte kalırlar. Okuması ders kitaplarındaki gibi yazılan
  **zaman ve seviye imleçleri** (t_A, Δt, 1/Δt, V_A, ΔV); bir izi takip edip değerini gösteren
  **takip noktaları** (istenirse tepe ya da çukura oturur).
- Kenarlara, tepelere ve çukurlara yapışan, değerini hep güncel tutan **ölçü okları** (Δt, T, V_pp) ve
  **büyütülmüş ayrıntılar**: çizimin bir parçası kendi penceresinde daha büyük.
- Varsayılan olarak **temanın renkleri**; her renk, kalınlık, çizgi (düz, kesikli, noktalı,
  nokta-çizgi) ve **veri noktası** (daire, kare, üçgen...) değiştirilebilir. İz başına volt/bölme ve
  konum, bantlarda her ize kendi ölçeği; **eğriler** örneklendiği gibi, **sin(x)/x** ya da
  **yumuşatılmış** (8-bit basamakları olmadan). Lejant ve okuma kutusu veriyi en az kapatan yere ya
  da sürüklendikleri yere gider.
- **Makale düzeninde**: birim, dergilerin ve SI kurallarının istediği gibi eksen başlığında bir kez,
  *Time (ms)*, ya da osiloskoptaki gibi her sayıda; **alt ve üst simgeler** (V_out, 10^-6) ve bir
  simge paleti (Ω, µ, τ, φ, ±...).
- **Tek tıkla siyah-beyaz** (B): beyaz kâğıtta siyah mürekkep, her iz çizgisi ve noktalarıyla
  ayrılır; dergiler, tezler ve renksiz yazıcılar için - PNG gri tonlu, PDF renksizdir - ve aynı
  tuşla renge dönülür.
- Tekerlek ya da kutuyla zoom, kaydırma, her değişikliği geri alma ve yineleme; **PNG (1x, 2x,
  4x), SVG ya da PDF** olarak dışa aktarma veya görüntüyü kopyalama; E bir PNG kaydeder. PDF
  **vektöreldir**: çizgiler ve yazı tipleri gömülü gerçek metin; baskıda keskindir, LaTeX ve Word
  onu olduğu gibi alır.
- **Ölçüm ve simülasyon bir arada**: bir figüre LTspice çıktısı (transient, dB ve fazıyla AC
  taraması, `.step` koşuları) ya da başka bir kayıt ekleyin. Ölçümle kendiliğinden hizalanır,
  onun ölçeğini alır, kendi renginde kesik çizgiyle çizilir; *Shift* ve *Line up* onu kaydırır.
- **Eğri uydurma**: bir ize uydurulan eğriden devrenin değerlerini okuyun: köşe frekansı ve yükselme
  süresiyle birlikte bir zaman sabiti, bir sinüs, bir çınlama (frekans, ζ, Q), bir köşe frekansı,
  ikinci dereceden bir filtre, bir eğim ya da direnç - her değer standart hatasıyla, eğri R²'siyle;
  denklem ve değerler bir tıkla figürde. Ya da ölçümün üstüne **kuramı** çizin: RC, RL ve RLC
  devreleri, filtreler, bir op-amp katı, bir diyot ya da kendi formülünüz
  (`R = 1.6k; C = 100n; 3.3*(1 - exp(-t/(R*C)))`). Harmoniklerde her çubuğun bitmesi gereken yeri bir
  çizgi gösterir: doluluk oranıyla kare dalga, üçgen, doğrultulmuş sinüs, RC filtreden geçmiş kare.
- **İstediğiniz gibi bir tablo**: ölçülenleri yeniden adlandırın, gizleyin, sıralayın; kendi
  satırlarınızı ekleyin (bir elemanın değeri, beklenen sonuç); uydurulan eğrinin değerleri de ± ile
  birlikte oraya yazılabilir.
- **Bütün raporda tek görünüm**: *Save as default* yeni figürleri bu figürün ayarlarıyla başlatır,
  *Use default* eski bir figürü onlara uydurur.
- **Baskı için**: **santimetre** cinsinden sayfalar (sayfa boyunca, orta boy, makale sütunu ya da
  istediğiniz genişlik) ve **punto** cinsinden etiketler; PNG, SVG ve PDF dosyaları bu genişliği
  taşır, figür kendi boyutunda gelir. Times New Roman genişliklerinde **serif yazı tipi**, Bode
  çizimleri için logaritmik eksenler ve sağ eksen, ve büyük yazıda da bozulmayan bir yerleşim
  (tablo sadeleşir, grafiğin altına geçer ya da küçülür; denetçi paneli bunu söyler).
- **Dışa aktarılan her görüntü imzalıdır**: üstte bir başlık bandı (*HUSBB HantekUSBBridge*),
  altta bir imza bandı (solda *bugra*, sağda *github.com/bugragungoz*), temanın stilinde -
  figürler, ekran, grafikler, Bode çizimleri ve osiloskobun kendi ekranı. İmza Ayarlar'dan
  kapatılabilir.

![Figure görünümü: not, ok, imleçler ve takip noktalarıyla figüre gönderilmiş, dışa aktarılmaya hazır bir kayıt (demo modu)](screenshot-figure.png)

**Kayıt ve dışa aktarma**
- Son 100-5000 kaydın **geçmişi**: ekranı dondurup ok tuşlarıyla geriye gidin.
- **Bütün kayıtlar bir bakışta**: tutulan ekranın altındaki şerit binlercesini küçük hâliyle çizer,
  bir sıçrama ya da kesinti göze çarpar; tıklayıp oraya gidin ya da en yüksek, en düşük, en büyük
  olanı buldurun.
- **Saatlerce kayıt**: her kayıt ham hâliyle ve ayarlarıyla doğrudan sıkıştırılmış tek bir dosyaya
  yazılır; sonra osiloskop olmadan açın, istediğiniz yerine gidin, ölçün, figür yapın. Ya da kayıt
  başına bir CSV veya **ölçüm logu**; hepsi belli bir süreden sonra kendiliğinden durabilir.
- **Ekranda sürükleyerek bir kesit seçin**; figür düzenleyiciye gönderin, yakınlaştırın, ölçün ya da
  CSV olarak kaydedin.
- **Görüntüler kimin yaptığını taşır**: yazar, bağlantı, başlık ve ne ölçüldüğü PNG (EXIF, XMP), SVG
  ve PDF dosyalarının içindedir; adı Ayarlar'dan değiştirin ya da kapatın.
- Bir log, değerlerin zamana göre figürü olarak açılır.
- **Tablonun istediği gibi CSV**, HUSBB'nin yazdığı her CSV için: virgül, noktalı virgül ya da
  sekme; ondalık nokta ya da ondalık virgül (Türkçe ve Avrupa Excel'i), bilimsel ya da düz sayılar,
  4-12 basamak, s, ms ya da µs cinsinden zaman ve en üstte `#` satırlarıyla osiloskobun ayarları.
  HUSBB bu biçimlerin hepsini geri okur.
- Tek tıkla **dışa aktarma** (PNG, CSV, WAV, CSV olarak spektrum ya da harmonikler); Save as ile
  **TXT (Excel), JSON, NumPy**, tek sayfalık **PDF rapor** veya **ekranı panoya kopyalama**
  (yazdırmak için ters renkli de).
- **Kurulum dosyaları:** analiz ayarları ile osiloskobun kanal, zaman tabanı, tetik, örnekleme ve
  jeneratör ayarları tek bir metin dosyasında; tezgâhı bilinen bir duruma geri getirir (geri
  yüklenen kurulum jeneratör çıkışını asla açmaz).
- **Oturumlar:** tüm geçmişi - her kaydı ayarlarıyla birlikte - sıkıştırılmış tek bir `.husbb`
  dosyası olarak kaydedin; sonra herhangi bir PC'de, osiloskop olmadan açıp kayıtlar arasında
  gezinin, ölçün, çözümleyin ve dışa aktarın. Ölçüm istatistikleri ve trend tüm oturumu kapsar.
  Açmak için bir `.husbb` veya `.ron` dosyasını pencereye sürükleyip bırakın; **Open** (Ctrl+O)
  her HUSBB dosyasını açar, **son açılanlar** (logodaki uygulama menüsü, Ctrl+K) son oturumları,
  ayar dosyalarını, figürleri ve veri dosyalarını listeler.
- **Uzaktan kontrol** (Ayarlar'dan açılana kadar kapalı): aynı bilgisayardaki betikler - Python,
  MATLAB, LabVIEW - TCP üzerinden SCPI tarzı komutlar göndererek ölçümleri ve dalga biçimlerini
  okur, osiloskop ve jeneratör ayarlarını değiştirir ve dosya kaydeder; HUSBB bu sırada osiloskobu
  göstermeye devam eder. Yalnızca yerel programlar bağlanabilir; bkz. [docs/REMOTE.md](REMOTE.md)
  ve [examples/remote.py](../examples/remote.py).

**Güvenli tasarım** - HUSBB yalnızca sabit bir listedeki komutları gönderir; firmware'deki fabrika,
EEPROM ve kalibrasyon komutları kodda reddedilir. **Demo modu**, jeneratörüyle birlikte bir DSO2D15'i
simüle eder.

Ayarlar'dan değiştirilen **33 tema**. Yedisi HUSBB'nin kendisinin: **Bugra** (varsayılan) - sıcak
siyah, tek yeşil vurgu, yuvarlak kontroller; **Bugra light** - baskıya uygun beyaz ekranlı sıcak
kâğıt tonu; **Lab** - koyu mavi zemin üzerinde arduvaz paneller ve kanal kartları; **Hantek** -
DSO2D15'in kendi ekranı, renk renk, ızgarası, kutuları ve etiketleriyle; **Graphite**, **Midnight**
ve **Paper**. Sekizinin köşesi, çerçevesi ve yazı tipi de kendine özgü: **Tonal** (purple, light,
green), **Peach**, **Bronze**, **Synthwave '84**, **Ink** ve **Blueprint**. On sekizi kod
düzenleyicilerden tanıdık: Nord, Dracula, Catppuccin, Tokyo Night, Gruvbox, Solarized ve diğerleri
([hepsi](THEMES.md)). Her temanın izleri renk körlüğünde de birbirinden ayrılır. Figürler ve dışa
aktarılan görüntüler temayı ya da kendilerine seçilen bir temayı izler.

**Hızlı kullanım** - logodaki **uygulama menüsü** dosyaları (açma, son açılanlar, oturumlar,
ayar dosyaları), yerleşimi, kılavuzları ve Ayarlar'ı toplar; Export menüsü yalnızca dışa aktarır
(Image, Data). **Ayarlar** (Ctrl+,) görünüm, görüntüler ve figürler, dışa aktarma ve dosyalar,
örnekleme, uzaktan kontrol ve About için birer sayfa sunar; sağ üstteki düğme yazarın GitHub
sayfasını açar. **Ctrl+K** her komutu birkaç harften bulur ("meas rise ch2", "export", "xy")
ve Enter ile çalıştırır; **arayüz boyutu** Ayarlar'dan ya da Ctrl + ve Ctrl - ile %90-%150 arası
ayarlanır; küçük dizüstü ekranlarında araç çubukları simgelere dönüşür. Osiloskop bağlanana kadar
ekran, bağlantının hangi adımda olduğunu - VISA sürücüsü, USB, oturum - ve her adımda ne
denenebileceğini gösterir; ilk açılışta kısa bir kart ekranda fareyle neler yapılabildiğini anlatır.
**Ctrl+Z** ekranda sürüklenerek değiştirilen ayarı, otomatik ayarı (Auto) ve kaldırılan ölçümü ya da
işareti geri alır; ekranın altındaki onay mesajında da bir **Undo** (geri al) düğmesi bulunur.
**Yeni sürüm** durum çubuğunda görünür; Settings > About'ta okunur, indirilir ve kurulur.

![Bir değerin nereden geldiği: tabloda CH1'in yükselme süresi seçili; %10 ve %90 seviyeleri ile ölçülen kenar ekranda işaretli (demo modu)](screenshot-marks.png)

![Grafikler: A ve B işaretçili ve notlu dalga şekli, spektrum, histogram ve frekans trendi; her birinde bir anlık görüntü ve istatistikleri (demo modu)](screenshot-graphs.png)

![Zaman ve spektrum: tepeler, THD, math ve FFT ayarları (demo modu)](screenshot-fft.png)

![Çubuklarla harmonikler: bir kare dalga (CH2) ve RC alçak geçirenden sonra kalanı (CH1), iki izin de üstünde ilk beş harmoniğin toplamı (demo modu)](screenshot-harmonics.png)

![Zarf, persistence, histogram ve bir ölçümün trendi (demo modu)](screenshot-analysis.png)

![Jeneratör: ARB2'ye yüklenen keyfi dalga CH1'de, spektrumu ve spektrogramıyla (demo modu)](screenshot-generator.png)

![Rezonanslı bir alçak geçiren filtrenin frekans yanıtı: kazanç ve faz, -3 dB bant genişliği ve faz payı, dahili jeneratörle taranmış (demo modu)](screenshot-bode.png)
