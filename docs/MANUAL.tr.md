# HUSBB kullanım kılavuzu

HUSBB, Hantek DSO2D15'i bilgisayarda gösterir ve kayıtlarını orada inceler: istatistikli ölçümler,
spektrum, matematik kanalı, seri protokol çözümleme, sinyal üreteci, frekans yanıtı, geçti/kaldı
testleri, kayıt ve raporlar. Bu kılavuz pencereyi ve sık yapılan işleri anlatır. Programın arayüzü
İngilizcedir; düğme ve menü adları burada da programdaki gibi **kalın** ve İngilizce yazılmıştır.
Tüm tuş ve fare işlemleri programda **F1** ile listelenir, **Ctrl+K** ise her komutu adıyla bulur.

[English manual](MANUAL.md)

**İçindekiler**

1. [Başlamadan önce](#1-başlamadan-önce)
2. [Programı ilk açma](#2-programı-ilk-açma)
3. [Pencere](#3-pencere)
4. [Osiloskop ekranında çalışma](#4-osiloskop-ekranında-çalışma)
5. [Osiloskobu ayarlama](#5-osiloskobu-ayarlama)
6. [Ölçümler](#6-ölçümler)
7. [Bilgisayarda analiz](#7-bilgisayarda-analiz)
8. [Sinyal üreteci](#8-sinyal-üreteci)
9. [Kayıtlar, dosyalar ve raporlar](#9-kayıtlar-dosyalar-ve-raporlar)
10. [Grafikler](#10-grafikler)
11. [Raporlar için figürler](#11-raporlar-için-figürler)
12. [Frekans yanıtı (Bode)](#12-frekans-yanıtı-bode)
13. [Geçti/kaldı testleri: limitler ve maskeler](#13-geçtikaldı-testleri-limitler-ve-maskeler)
14. [Uzaktan kontrol](#14-uzaktan-kontrol)
15. [Sorun giderme](#15-sorun-giderme)
16. [Tuşlar ve fare](#16-tuşlar-ve-fare)

## 1. Başlamadan önce

Gerekenler:

- Bir Hantek **DSO2D15** ve **arka** USB portuna takılan bir USB A-B kablosu.
- Windows 10 veya 11 (64 bit). HUSBB Linux'ta da derlenir.
- Hantek'in kendi yazılımında olduğu gibi USBTMC destekleyen bir **VISA** kütüphanesi: **Keysight IO
  Libraries Suite** (kurulum dosyası Hantek CD'sinde `Driver/IOLibSuite_*.exe` altındadır) veya
  **R&S VISA**. VISA kurulunca osiloskop Aygıt Yöneticisi'nde *USB Test and Measurement Devices*
  altında görünür.

Bütün portları USB 3 olan bir dizüstü bilgisayarda, bilgisayarla osiloskop arasına bir **USB 2.0
hub** takın: hub olmadan DSO2D15 birkaç dakika sonra bağlantıdan düşebilir
([ayrıntılar](#15-sorun-giderme)).

Osiloskop yanınızda değil mi? HUSBB'yi **demo modunda** başlatın (açılış ekranında ya da
Settings'te): üreteci de çalışan, benzetimi yapılmış bir DSO2D15. Programı öğrenmek için idealdir.

## 2. Programı ilk açma

HUSBB'yi açın ve osiloskobu takın. Osiloskop yanıt verene kadar ekran bağlantının nereye kadar
geldiğini - VISA kütüphanesi, USB, oturum - ve her adımda ne denenebileceğini gösterir: VISA
bulunamazsa indirme bağlantısını, osiloskop beklenirken USB ipuçlarını. Bağlanınca osiloskobun
modeli ve seri numarası durum çubuğunda görünür ve izler gelmeye başlar; saniyede yaklaşık 1,5 kayıt
(bu, DSO2D15'in USB üzerinden kendi sınırıdır).

HUSBB bağlıyken osiloskobun ön panel tuşları kilitlidir. Sağ üstteki **Live link** anahtarı
osiloskobu serbest bırakır: kapalıyken HUSBB hiçbir şey göndermez ve tuşlar yaklaşık 5 saniye sonra
açılır; açıkken HUSBB kontrolü yeniden alır.

İlk çalıştırmada küçük bir kart, ekranda fareyle neler yapılabildiğini gösterir; bir kez
kapattığınızda bir daha çıkmaz.

HUSBB tek kopya çalışır: yeniden başlatılınca ya da bir dosyasına çift tıklanınca açık olan pencereyi
öne getirir.

## 3. Pencere

![HUSBB penceresi: araç çubuğu, osiloskop ekranı, yan panel ve ölçüm tablosu (demo modu)](screenshot-scope.png)

**Araç çubuğu** (üstte):

- **Logo** uygulama menüsünü açar: **Open...** (Ctrl+O: oturum, uzun kayıt, ayar dosyası, figür veya
  CSV), **Open recent**, **Save session...** ve **Save setup...**; pencerede neyin görüneceği (yan
  panel, tablo, tam ekran); **Find a command** (Ctrl+K), **Keys and mouse** (F1) ve **Help and
  about** altında İngilizce ve Türkçe kılavuzlar ile ipuçları.
- **Run / Stop** (Space), **Single** (S) ve **Auto** (osiloskopta otomatik ayar; Ctrl+Z bütün
  ayarları geri getirir).
- Görünümler: **Time**, **Time + FFT**, **FFT**, **XY**, **Graphs**, **Bode** (F tuşu sırayla
  geçer) ve **Figure** (bölüm 11).
- **Hold** (H): osiloskop çalışmaya devam ederken ekranı dondurur; ok tuşları ve ekranın altındaki
  şerit son kayıtlar arasında gezer. **Resume** (veya Esc) canlı kayıtlara döner.
- **Live link**: açıkken HUSBB osiloskobu sürekli okur ve osiloskobun kendi tuşları kilitlidir;
  kapalıyken hiçbir şey göndermez, tuşlar yeniden çalışır. **Export**: E veya tek tık geçerli
  görünümü dışa aktarma klasörüne kaydeder, yanındaki ok Export menüsünü açar (bölüm 9). Dişli simgesi
  **Settings**'i açar (Ctrl+,). Figure görünümünün kendi Export'u vardır.
- Araç çubuğu aynı zamanda **başlık çubuğudur**: boş bir yerinden sürükleyince pencere taşınır, çift
  tıklayınca ekranı kaplar ya da eski boyutuna döner; sağ ucunda küçült, ekranı kapla ve kapat vardır.

**Osiloskop ekranı** (ortada): osiloskobun renklerinde izler (CH1 sarı, CH2 yeşil, matematik
pembe), kanal işaretçileri (1, 2, M), tetik seviyesi (T) ve tetik noktası (▼); üstte durum
(Triggered, Not triggered, Stopped, Held, Demo). Altındaki satırda ölçekler, örnekleme hızı, kayıt
uzunluğu ve tetik yazar.

**Yan panel** (sağda), beş sekme:

| Sekme | İçindekiler |
|---|---|
| **Scope** | kanallar, yatay eksen, osiloskobun kendi edinim ayarları, tetik |
| **Analysis** | bilgisayarda edinim (ortalama, zarf), görüntü, matematik, spektrum, seri çözümleme, referanslar |
| **Measure** | imleçler, işaretler, maske testi, limitler, gösterilecek ölçümler |
| **Generator** | çıkış, dalga şekli, modülasyon, burst, keyfi dalga şekilleri ve dalga düzenleyici |
| **Record** | geçmiş, oturumlar, dalga şekli kaydı, ölçüm günlüğü |

Her sekmede sürekli kullanılanlar açıktır. Bir bölümün sonundaki **More** seyrek ayarları açar ve
içinde olağan dışı olanı yazar (*Inverted* gibi); başlığın yanındaki **ⓘ** üzerine gelince bölümü
açıklar.

**Ölçüm tablosu** (altta), üç sekme: **Measurements**, **Trend** ve **Decode**. Büyütmek için üst
kenarını sürükleyin.

**Durum çubuğu**: kaynak (osiloskop veya demo), saniyedeki kayıt sayısı (üzerine gelince geçmişin
uzunluğu), 10 saniyeyi geçince kaydın en son ne zaman değiştiği, uzaktan kontrol açıkken
`remote :port`, süren bir kaydın ya da logun ne kadar süredir çalıştığı (tıklayınca Record sekmesi
açılır) ve sağda sürüm - daha yenisi varsa yanında o da yazar, tıklayınca Settings > About
açılır - ile github.com/bugragungoz'u açan düğme.

**Settings** (dişli simgesi, Ctrl+,) her konu için bir sayfa sunar:

- **Appearance**: üç grupta 33 tema - **HUSBB** (kendi yedisi: Bugra, Bugra light, Lab, DSO2D15'in
  kendi ekranıyla Hantek, Graphite, Midnight, Paper), **With a design** (köşesi, çerçevesi ve yazı
  tipi kendine özgü olanlar) ve **Well-known** (kod düzenleyicilerden tanıdık olanlar); üstüne gelince
  kısa açıklaması çıkar, Ctrl+K da adıyla bulur ([liste](THEMES.md)) - arayüz boyutu (%90-150, ayrıca Ctrl + / Ctrl - / Ctrl 0), yakınlaştırılmış ekranın
  üstündeki **genel bakış şeridi** (bölüm 4), **başlık çubuğu** (HUSBB'nin kendisininki veya
  sistemin), pencerenin açılışta ekranı kaplaması ve kanalların adları.
- **Images and figures**: her yeni figürün başlangıç ayarları (mürekkep, tema, stil, boyut, baskı
  genişliği, eksen etiketleri, PNG çözünürlüğü, SVG dosyalarındaki metin, yazı tipi, birimler,
  ızgara, eğriler, lejantın, imleç okumasının ve ölçüm tablosunun yeri) ve dışa aktarılan
  görüntülerdeki **imza**; ekrandaki kaydın önizlemesiyle. Bir figür kendi
  ayarlarını buraya tek tıkla verebilir (bölüm 11).
- **Export and files**: dışa aktarma klasörü, E'nin neleri kaydedeceği, dosya adlarının başı ve
  önizlemeli **CSV biçimi**.
- **Acquisition**: geçmişin uzunluğu, **kayıt hızı** (bölüm 5) ve demo modu.
- **Remote control** (bölüm 14) ve **About HUSBB** (sürüm, bağlantılar, tuşlar).

**Güncellemeler**: HUSBB açılışta github.com'a daha yeni bir sürüm olup olmadığını sorar (yalnızca bu
soru gönderilir; **Settings > About HUSBB**'dan kapatılır). Varsa aynı sayfa yenilikleri gösterir;
**Download the update** dosyayı indirir ve SHA-256 özetini GitHub'ınkiyle karşılaştırır, **Close and
update** HUSBB'yi kapatır, yeni sürümü yerine koyar ve açar. Kurulu kopyayı kurulum dosyası günceller,
bu yüzden önce Windows onay ister; taşınabilir exe'nin eskisi yenisinin yanında kalır. Ayarlar korunur.
Bir kayıt sürerken güncelleme bekler.

Küçük dizüstü ekranlarında (pencere 960 x 600'e kadar küçülür) araç çubuklarının yazıları simgelere
dönüşür; adını görmek için simgenin üzerine gelin. Ölçüm tablosu sığmayan sütunları göstermez.

## 4. Osiloskop ekranında çalışma

**Sürükleyerek ayarlayın**, tıpkı osiloskobun düğmeleri gibi:

- Bir kanalın işaretçisini (**1**, **2** veya **M**) yukarı aşağı sürükleyerek izini kaydırın.
- Sağ kenardaki **T**'yi sürükleyerek tetik seviyesini ayarlayın.
- Üstteki **▼**'yi sürükleyerek tetik konumunu ayarlayın.

İz, bir kılavuz çizgisi ve değeriyle birlikte işaretçiyi izler; ayar, fareyi bıraktığınızda
osiloskoba gider. İşaretçiye çift tıklamak onu ortalar (T için: sinyalin ortası). **Ctrl+Z** veya
ekranın altındaki mesajda çıkan **Undo** bağlantısı değişikliği geri alır.

**Bir kesit seçme**: arka planı sürükleyerek kaydın bir kısmını seçin. Yatay bir çekiş yalnızca zamanı,
kutu şeklinde bir çekiş genlik aralığını da seçer. Siz karar verirken ekran tutulur: **Send to figure**
tam bu kesiti figür düzenleyicide açar, **Zoom in** yalnızca onu gösterir, **Measure** zaman
imleçlerini uçlarına koyup arasını ölçer, **CSV** örneklerini kaydeder. Esc seçimi bırakır ve canlı
kayıtlar sürer. Ekran yakınlaştırılmışken seçmek için Shift'i basılı tutun.

![Sürükleyerek seçilmiş bir kesit ve onunla yapılabilecekler (demo modu)](screenshot-area.png)

**Kaydı yakınlaştırma ve kaydırma**: fare tekerleği işaretçinin olduğu yere yakınlaştırır, arka
planı sürüklemek yakınlaştırılmış kaydı kaydırır, Esc veya eksenlere çift tıklamak bütün kaydı
yeniden gösterir. Yakınlaştırma yalnızca bilgisayardadır: osiloskobun time/div ayarı değişmez.

Ekran kaydın bir kısmını gösterirken üstteki **şerit** kaydın tamamını küçük olarak gösterir;
ekrandaki kısım çerçevelidir, tetik noktası ve zaman imleçleri de işaretlidir. Kayıt boyunca gezmek
için çerçeveyi, daha fazlasını ya da azını görmek için uçlarını sürükleyin; çerçevenin dışına basmak
oraya gider, tekerlek yakınlaştırır, çift tıklamak kaydın tamamını gösterir. Yakınlaştırılmış
spektrumda da aynı şerit vardır.

**Sağ tık** ekran menüsünü açar: işaretçinin altındaki izi **Measure** ile ölçün (frekans, periyot,
tepeden tepeye, yükselme süresi ve daha fazlası - bir ölçümü eklemeden önce üzerine gelerek nerede
ölçüleceğini görebilirsiniz), imleçler, ölçümlerin hangi aralıkta alınacağı, tutma (hold), ekranı
kopyalama, figüre gönderme, dışa aktarma ve otomatik ayar; yakınlaştırılmışken bütün kayıt, işaret
varken işaretleri temizleme.

**İmleçler** (Measure sekmesi veya ekran menüsü): **Time** imleçleri A ve B gerçek örneklere
yapışır, her izin iki noktadaki değerini Δt ve 1/Δt ile birlikte okur; **Voltage** imleçleri bir
iz üzerinde iki seviyedir. Kesikli çizgileri sürükleyin.

**İşaretler**: bir örneği işaretlemek için ize çift tıklayın (zamanı ve değeri ekranda kalır);
kaldırmak için işarete sağ tıklayın.

**Tutma ve geçmiş**: H ekranı tutar; ← ve → son kayıtlar arasında gezer, **Resume** (veya Esc) geri
döner. Osiloskobun üzerine çoktan yenisini çizdiği bir aksaklığı yakalamak için kullanın.

Tutulan ekranın altındaki **şerit** bütün kayıtları bir arada gösterir: her kayıt, en düşük
değerinden en yükseğine bir sütundur ve her kanalın kendi satırı vardır. Böylece binlerce kaydın
içindeki tek bir kesinti ya da sıçrama göze çarpar. Üzerine gelince zamanı ve değerleri yazar;
tıklamak ya da sürüklemek oraya götürür. Sağ tık en yüksek ya da en düşük değerli, tepeden tepeye en
büyük ya da en küçük kaydı bulur. Uzun bir kaydın tamamı şerittedir, bellekteki kısmı biraz daha açık
renktedir.

## 5. Osiloskobu ayarlama

Bunların hepsi **Scope** sekmesindedir. Her değer, değişiklikten sonra osiloskoptan geri okunur;
böylece panel her zaman osiloskobun gerçekte ne yaptığını gösterir.

- **Channel 1 / Channel 2**: osiloskopta açık/kapalı, yalnızca HUSBB'de göster/gizle (göz simgesi),
  **Scale** (V/div), **Position**, **Coupling** (DC, AC, GND) ve **Probe** (1x-1000x); **More**
  altında ize bir **ad** (Vin, Vout... işaretçisinin yanında, tabloda, grafiklerde ve raporda
  görünür), **Measures**, **20 MHz limit** ve **Invert**. Listeden seçmek için ölçek değerine
  tıklayın ya da − ve + kullanın.
- **Akım**: **Measures** ayarı (**More** altında) *Current* olan kanal her yerde amper gösterir:
  ekranda, ölçümlerde, figürlerde ve dosyalarda. **Shunt**, gerilimin üzerinden alındığı dirençtir; akım probu için amper
  başına voltunu girin (100 mV/A, 100 mΩ demektir). Toprak kıskaçlarına dikkat: iki probun toprağı
  osiloskopta birleşiktir, bu yüzden şöntü bir ucu topraklanabilecek yere koyun. **Measure power**
  güç ölçümlerini tabloya ekler (bölüm 6); Math'teki *CH1 x CH2* de o zaman watt olarak gücün zamana
  göre değişimidir. Osiloskobun kendisi, tetik seviyesi dahil, voltla çalışmaya devam eder.
- **Horizontal**: **Time/div**, **Position** (0, tetik noktasını ortaya geri getirir), **Mode** (YT,
  XY, Roll), örnekleme hızı ve kayıt uzunluğu; ekran yakınlaştırılmışken yakınlaştırma ve **Reset**.
- **Acquisition (scope)**: osiloskobun kendi edinim **Type** ayarı - normal, ortalama, tepe algılama
  (yavaş time/div'de dar darbeleri korur), yüksek çözünürlük - ve **Memory** derinliği.
- **Trigger**: sekiz tür - kenar, darbe genişliği, eğim, zaman aşımı, pencere, aralık, runt ve video
  - kaynak, eğim, mod (Auto, Normal, Single), **Level** (**50%** düğmesi seviyeyi sinyalin ortasına
  ayarlar), holdoff, gürültü bastırma ve **Force trigger** ile.

Araç çubuğundaki **Auto**, osiloskobun otomatik ayarını çalıştırır; bütün ayarları değiştirir ve
**Ctrl+Z** hepsini geri getirir.

HUSBB yalnızca sabit bir listedeki komutları gönderir: firmware'in fabrika, EEPROM ve kalibrasyon
komutları kodda reddedilir.

**Kayıt hızı** (Settings > Acquisition): DSO2D15'te her sorgu yaklaşık 0,2 s sürer; bir kayıt bir
başlık ve kanal başına bir paketten oluşur. **With every record** seçiliyken HUSBB her kayıtta
osiloskobun ayarlarından birini de geri okur; osiloskobun kendi tuşlarıyla yapılan bir değişiklik
birkaç saniyede görünür. **Every 4th record** saniyede dörtte bir ile üçte bir arası daha fazla
kayıt verir; volt, ofset ve örnekleme hızı her durumda her kayıtla gelir, HUSBB'den yapılan
değişiklikler de hemen geri okunur.

## 6. Ölçümler

### Ekleme ve kaldırma

- **Measure** sekmesi, iz başına 40 ölçümü ve kanallar arası iki ölçümü listeler; her birinde
  kaynak başına (CH1, CH2, MATH) bir onay kutusu vardır: önce sık kullanılanlar, kalanı **More**
  altında.
- Tablonun üstündeki **+ Add** aynı listeyi açar.
- Osiloskop ekranına sağ tıklayın: **Measure**, işaretçinin altındaki iz için ölçüm ekler.
- Ctrl+K: "meas rise ch2" yazıp Enter'a basın.

Bir satırı, üzerine gelince görünen × ile, sağ tık menüsünden ya da seçiliyken **Delete** ile
kaldırın; Ctrl+Z geri getirir. Satırın yerini değiştirmek için **satırı sürükleyin**: bir çizgi
nereye gideceğini gösterir. Bir ölçümün ne anlama geldiğinden emin değil misiniz? Measure
sekmesinde (ya da ekranın sağ tık menüsünde) adının üzerine gelin; tek satırlık tanımı görünür.

### Tablo

Her satır, ekrandaki kaydın değerini ve son sıfırlamadan bu yana istatistikleri gösterir:
**mean (ortalama), min, max, σ ve count (sayı)**, son değerlerin küçük bir çizgi grafiğiyle.
**Reset statistics** istatistikleri yeniden başlatır (bir ayar değiştiğinde de yeniden başlarlar).
Bir satırın **trendini** görmek için ona çift tıklayın.

**Değerin nereden geldiğini görün**: bir satırın üzerine gelince ekran, değerin neyden alındığını
işaretler - seviyeler (top, base, %10, %50, %90, max, min, ortalama, RMS), kenarlar ve aralıklar
(bir periyot, bir darbe genişliği, bir yükselme süresi, kanallar arası gecikme) - ve sol üstteki bir
satır nasıl ölçüldüğünü anlatır. Çalışırken işaretlerin kalması için satıra tıklayın; kaldırmak
için yeniden tıklayın veya Esc'ye basın.

![CH1'in yükselme süresi seçili: %10 ve %90 seviyeleri ve ölçülen kenar (demo modu)](screenshot-marks.png)

**Copy** tabloyu sekmeyle ayrılmış olarak panoya koyar, bir hesap tablosuna yapıştırabilirsiniz;
bir satırın sağ tık menüsü tek bir değeri veya satırı ya da tabloyu temel birimlerde (Hz, s, V)
birim sütunuyla düz sayılar olarak kopyalar.

### Kaydın bir kısmı ve döngü başına istatistik

Neyin ölçüleceğini Measure sekmesindeki **Over** (veya ekran menüsündeki **Measure over**) seçer;
bütün kayıt ölçülmüyorsa tablonun üstündeki bir düğme bunu yazar:

- **Whole record** - bütün örnekler;
- **Screen** - yakınlaştırılmışken ekranın gösterdiği kısım;
- **Between the cursors** - A ve B zaman imleçlerinin arası (bu seçimle imleçler açılır).

Ölçülen kısmın dışı ekranda karartılır. **Over**'ın altındaki **Statistics** ayarı **Per record** (kayıt
başına bir değer: döngülerinin ortalaması) ile **Per cycle** (her kaydın her periyodu, genişliği,
doluluk oranı, yükselmesi ve düşmesi sayılır; böylece min, max ve σ döngüden döngüye titreşimi
(jitter) gösterir) arasında değiştirir.

### Ölçümler nasıl alınır

- **Top ve base**, bir darbenin düz seviyeleridir (üst ve alt yarısının en sık değeri); sinüs veya
  üçgende bunlar max ve min'dir.
- **Kenarlar**, base ile top arasındaki %50 seviyesinin geçişleridir; gürültüye karşı %10
  histerezis kullanılır. Periyot ve frekans yükselen kenarlardan ölçülür (tek yükselen kenar varsa
  düşen kenarlardan).
- **Yükselme ve düşme süreleri**, base'den top'a %10 ile %90 arasıdır ve kayıttaki kenarların
  ortalamasıdır.
- **THD**, 2'nciden 50'nciye kadar bütün harmoniklerin toplamının temel bileşene oranıdır, yüzde
  olarak; kayıttaki tam periyotlar üzerinden alınır (bölüm 7, *Harmonikler*) ve ekran onları
  işaretler.
- **Güç** için bir kanalda gerilim, diğerinde akım olmalıdır (Scope sekmesindeki *Measures*). Tam
  periyotlar üzerinden **real power** (aktif güç, P) gerilim ile akımın çarpımının ortalaması,
  **apparent power** (görünür güç, S) iki RMS değerinin çarpımı, **reactive power** (reaktif güç, Q)
  S² - P²'nin kareköküdür; akım öndeyse eksidir. **Power factor** harmonikler dahil P / S'dir, **cos
  φ** ise yalnızca temel bileşenlerinkidir: akım bozuksa ikisi farklı çıkar. P eksi çıkıyorsa
  ikisinden biri ters bağlıdır (**Invert** çevirir) ya da güç geri akıyordur.
- Yaklaşık iki örnekten kısa süreler çözünürlük sınırındadır: daha hızlı bir time/div kullanın.

### Trend ve günlük

**Trend** sekmesi bir ölçümü zamana karşı çizer (seçili satır, yoksa ilk satır). **Measurement
log** (Record sekmesi) her yeni kayıt için zamanı ve tablodaki bütün ölçümleri içeren bir CSV satırı
yazar - uzun süreli testler için uygundur. **Stop after** onu bir dakika ile bir gün arasında
seçilen sürenin sonunda kendiliğinden durdurur; dosya Settings'teki CSV biçimini izler ve **Open**
(Ctrl+O) onu değerlerin zamana göre figürü olarak açar.

## 7. Bilgisayarda analiz

Hepsi **Analysis** sekmesindedir; hiçbiri osiloskobu değiştirmez.

- **Averaging and envelope**: **Normal** (her kayıt geldiği gibi), **Average** (2-256 kayıt: daha az
  gürültü, kararlı ve tetiklenmiş bir sinyalde 8 bitten daha ince çözünürlük), **Envelope** (son
  değişiklikten bu yana her örneğin min ve max'ı: titreşimi ve aksaklıkları yakalar).
- **Display**: **Persistence** (kalıcılık: kapalı, kısa, orta, uzun, sonsuz), çizim (**Linear**,
  **Sin(x)/x**, **Step**); **More** altında eksen etiketlerinin hangi kanalı izleyeceği, örnek
  noktaları, voltaj histogramı ve ölçümlerin ekranda bir kutu olarak gösterilmesi.
- **Math**: CH1+CH2, CH1−CH2, CH2−CH1, CH1×CH2, CH1÷CH2, ters çevirme, mutlak değer, türev, integral,
  sıfır fazlı alçak geçiren filtre, AC kısmı veya kendi birimiyle `ch1`, `ch2` ve `t`'den oluşan bir
  **formül** - W cinsinden `ch1 * ch2`, aralarındaki bir dirençten geçen akım için A cinsinden
  `(ch1 - ch2) / 1.6k`, dB cinsinden `db(ch2 / ch1)`; **Examples** başka örnekler verir, sayılar
  `p n u m k M G` öneklerini alır. Matematik izini kaydırmak için **M** işaretçisini sürükleyin;
  **Auto** ölçeğini yeniden sığdırır.
- **Spectrum (FFT)**: **Show** ile spektrum ya da çubuklar halinde **harmonikler** (aşağıda); pencere
  (dikdörtgen, Hann, Hamming, Blackman-Harris, flat top), seçilen bir izin tepeleri, doğrusal
  veya logaritmik frekans; **More** altında izler, ortalama veya tepe tutma, bir **spektrogram**, dB
  ölçeğinin üstü ve **tepe listesinin** uzunluğu. Listede temel frekans, THD (aşağıdaki
  harmoniklerinki), sinüs dalgaları için de ekranda yaklaşık 7 periyot isteyen THD+N, SNR, SINAD ve
  ENOB vardır. **Span**, görünümün kendiliğinden gösterdiği aralıktır: *Harmonics* o izin sinyalini
  izler ve onuncu harmoniğine kadar gösterir; *Whole* örnekleme hızının yarısına kadar her şeyi
  gösterir. Liste harmonikleri adlandırır (H1, H3...); aralığın dışında kalan bir tepe listede
  gridir ve görünümün kenarında bir okla gösterilir. Spektrumda tekerlek frekansı yakınlaştırır,
  sürüklemek frekans boyunca kaydırır, Shift+tekerlek dB ölçeğini kaydırır. Çift tık yakınlaştırmayı
  bitirir; sonraki çift tık harmonikler ile tüm aralık arasında geçer. Menüsü için sağ tıklayın
  (aralık, pencere, ortalama...). Seviyeler tepenin en üstünde okunur ve desibelin birkaç yüzde
  biri kadar doğrudur. Spektrumun üstündeki *Δf*, iki frekansın ayırt edilebilmesi için aralarında
  ne kadar fark olması gerektiğidir, yani bir bölü kaydın süresi: daha yavaş bir time/div birbirine
  daha yakın frekansları ayırır.
- **Serial decode**: iki kanal üzerinde **UART** (baud hızı algılamayla), **I2C**, **SPI**, **CAN**,
  **LIN** ve **1-Wire**. Baytlar izlerin altındaki bir şeritte ve tablonun **Decode** sekmesinde
  görünür; metin ASCII olarak gösterilir, **Save CSV** ile kaydedilir. Listedeki bir öğenin üzerine
  gelince ekranda gösterilir; tıklayınca kayıt tutulur ve ekran o öğeye yakınlaşır. Çözümleme bit
  başına birkaç örnek ister: time/div çok yavaşsa listenin üstündeki not bunu söyler. 1-Wire için
  reset darbesinde (yaklaşık 480 µs'lik bir düşük seviye) tetikleyin.
- **Reference waveforms**: bir izi referans 1 veya 2 olarak saklayın, bir CSV yükleyin (s cinsinden
  zaman, değer), gösterin veya gizleyin, CSV olarak kaydedin. Referanslar kendi zaman ve voltaj
  ölçeklerini korur.

### Harmonikler

**FFT** ve **Time + FFT** görünümlerinin üstündeki **Spectrum | Harmonics** düğmesi, bir sinyalin
kaçıncı harmonikten ne kadar içerdiğini bir enerji analizörü gibi gösterir: her harmonik için bir
çubuk, üstünde değeriyle.

![Bir kare dalganın (CH2) ve RC alçak geçiren filtreden sonra kalanın (CH1) 25'inciye kadar harmonikleri; 5'inci seçili olduğu için izlerin üstünde H1'den H5'e kadarki toplam çizili (demo modu)](screenshot-harmonics.png)

- **Çubukların anlattığı**: temel bileşenin yüzdesi, RMS değeri ya da temel bileşenin kaç desibel
  altında olduğu (**Height**); 10'uncu, 25'inci ya da 50'nci harmoniğe kadar (**Up to**); CH1, CH2 ve
  MATH yan yana. Yanlarında her birinin **THD**'si (2'nciden 50'nciye kadar hepsi birlikte), temel
  frekansı f₀, onun RMS değeri H1, ortalaması DC ve en güçlü harmoniklerin tablosu durur.
- **Yakından bakma**: tekerlek küçük harmonikleri büyütür, çift tık bütün ölçeği geri getirir. Bir
  çubuğun ya da tablodaki bir satırın üzerine gelince frekansı, yüzdesi, RMS değeri ve fazı okunur.
- **Harmoniklerin dalgayı kurması**: bir çubuğa tıklayın, seçili kalsın. Time + FFT görünümünde izin
  üstüne o harmoniğe kadarki hepsinin toplamı, kesikli olarak da yalnızca o harmonik çizilir. Yeniden
  tıklamak seçimi kaldırır.
- **Nasıl hesaplanır**: tam sayıda periyot üzerinden, böylece hiçbir harmonik öbürüne karışmaz ve bir
  kare dalga her zaman tabanında %33,3, %20,0, %14,3 değerlerini verir. Ekranda bir buçuk periyot
  yeter, fazlası sonucu keskinleştirir; çubuklar örnekleme hızının yettiği yere kadar gider. Periyodu
  HUSBB kayıttan bulur. Bulamadığı bir sinyal için ya da şebekeye sabitlemek için **Fundamental**
  değerini verin (Analysis sekmesinden ya da sağ tık menüsünden 50 Hz, 60 Hz ya da başka bir
  frekans); **Find** yeniden aramaya döner.
- **Birkaç kayıt birlikte**: **Combine** 4, 16 ya da 64 kaydın ortalamasını alır ya da en yüksek
  değerleri tutar.
- **Limits** (Analysis sekmesi, sağ tık menüsü ya da arama) her çubuğun üstüne, bir standardın izin
  verdiği en büyük değere bir çizgi çeker. Sınırı aşanlar kırmızıdır, tabloda işaretlenir;
  çubukların üstündeki satır hangi harmonikler olduğunu söyler. *EN 50160* alçak gerilim şebekesinin
  gerilimi içindir: 25'inci harmoniğe kadar, THD en çok %8. *IEC 61000-3-2* (A sınıfı) bir cihazın
  şebekeden çektiği akım içindir: 40'ıncıya kadar amper olarak; akım probuna ya da şönte ayarlanmış
  bir kanal ister. *Within, 4 in the noise*, sınırlardan dördünün kayıttaki gürültünün
  gizleyebileceği düzeyin altında kaldığını söyler.
- **Her harmoniğin gücü** (**Height**: W) bir kanalda gerilim, öbüründe akım ister (kanalın More
  bölümündeki *Measures*). Yukarı giden çubuk yükün aldığı güçtür; aşağı giden geri akan güçtür, bir
  doğrultucunun harmoniklerinin şebekeye yaptığı gibi. Çubukların yanında aktif güç P, güç faktörü,
  S, Q ve cos φ durur; tablo her harmoniğin taşıdığı gücü ve akımının geriliminden ne kadar geride
  olduğunu (φ) verir. P, bunların hepsiyle ortalama değerlerin taşıdığı *P of the DC*'nin toplamıdır.
  Her şey eksi çıkıyorsa akım probu ters takılmıştır. Soluk çubuk gürültüde kaybolan bir harmoniğindir.
- **Dışarı alma**: hesap tablosu için **Copy the table** (sağ tık); sıra, frekans, RMS, yüzde ve fazı
  50'nciye kadar içeren bir dosya için **Export** (E ya da menüsündeki *Harmonics as CSV*); rapor için
  **Send to figure** (bölüm 11).

Sinyal ekran yüksekliğinin çoğunu kaplasın (V/div): küçük harmonikler osiloskobun 8 bitinin tamamını
ister. Osiloskobun dönüştürücüsü de kendinden biraz bozulma ekler; ne kadar olduğunu temiz bir
sinüsün harmonikleri gösterir.

Sınırlar bir sinyalin nerede durduğunu bir bakışta gösterir, uygunluk testi değildir: standartlar
bunu bir hafta boyunca 10 dakikalık ortalamalarla ya da kendine özgü bir düzenekle tarif eder. EN 50160
değerleri 2010 baskısınındır; 2019 değişikliğinde ve 2022 baskısında 15'inci ve 21'inci harmoniğin
değerleri farklıdır (burada %0,5), bu ikisine standarttan bakın. IEC 61000-3-2'nin aydınlatma, taşınabilir
aletler, bilgisayar ve televizyon için başka sınırları vardır (B, C ve D sınıfları). Osiloskobu
diferansiyel prob ya da trafo olmadan asla şebekeye bağlamayın.

## 8. Sinyal üreteci

**Generator** sekmesi DSO2D15'in dahili sinyal üretecini kullanır.

- **Output**: açık/kapalı. Açmadan önce çıkışa neyin bağlı olduğunu kontrol edin.
- **Waveform**: sinüs, kare, rampa, üstel, gürültü, DC ve dört keyfi dalga yuvası ARB1-ARB4; frekans,
  genlik (tepeden tepeye), ofset, doluluk oranı veya simetri ile.
- **Modulation** (AM, FM) ve **Burst** (N döngü veya sonsuz; harici ya da elle tetiklenir).
- **Arbitrary waveform**: şekillerden, bir **formülden** (bir periyot üzerinde `sin`, `sq`, `tri`,
  `saw`, `exp`...), içe aktarılan bir dosyadan (CSV/TXT, osiloskobun `.arb` dosyası, WAV) veya
  **ekrandaki kayıttan** dalga oluşturmak için **Open the wave editor**; ters çevirme, tersine
  oynatma, ±1'e sığdırma, yumuşatma, geri alma; `.arb` veya `.csv` olarak kaydetme. **Load into ARBn
  on the DSO2D15** dalgayı bir yuvaya gönderir (osiloskop kapatılınca da saklar) ve seçer.

## 9. Kayıtlar, dosyalar ve raporlar

**History** (Record sekmesi): son 100-5000 kayıt bellekte tutulur (**Keep**). H ekranı
tutar, ok tuşları kayıtlar arasında gezer; **Clear** geçmişi boşaltır.

**Oturumlar**: **Save session...** bütün geçmişi - her kaydı ayarlarıyla birlikte - sıkıştırılmış
tek bir `.husbb` dosyasına yazar. **Open session...** (veya dosyayı pencereye sürükleyip bırakmak)
onu canlı osiloskobun yerine gösterir; herhangi bir bilgisayarda ve osiloskop olmadan kayıtlar
arasında gezebilir, ölçebilir, çözümleyebilir ve dışa aktarabilirsiniz; istatistikler ve trend bütün
oturumu kapsar. **Close session** canlı osiloskoba ve önceki ayarlara döner.

**Ayar dosyaları** (uygulama menüsü): **Save setup...** analiz ayarlarını ve osiloskobun kanallarını,
zaman tabanını, tetiğini, edinim ayarlarını ve üretecini tek bir metin dosyasına yazar; **Open
setup...** düzeneği o duruma geri getirir. Geri yüklenen bir ayar dosyası üreteç çıkışını asla
açmaz.

**Uzun kayıt** (Record sekmesi, **Recording**): **Start recording** gelen her kaydı ham hâliyle ve
ayarlarıyla doğrudan diske yazar; dakikalarca ya da günlerce, geçmişin ne kadar tuttuğundan bağımsız.
**One file** sıkıştırılmış tek bir `.husbb` dosyasıdır: oturum gibi, herhangi bir bilgisayarda ve
osiloskop olmadan açılır; istediğiniz yerine gidip ölçebilir, figür yapabilir ya da **As CSV...** ile
CSV'ye dökebilirsiniz. Uzun bir kayıt en çok 5000 kayıtlık parçalar hâlinde açılır; ok tuşları ve
ekranın altındaki şerit (bölüm 4) parçadan parçaya geçer. Program ya da bilgisayar kapansa bile son birkaç saniyeye kadar
yazılanlar durur. **CSV files** ise başka programlar için yeni bir klasöre kayıt başına bir CSV yazar.
**Stop after** kaydı kendiliğinden bitirir, **Open the last** son kaydı açar; **Always record when the
scope is connected** (başta kapalı) her bağlantıda kaydı kendisi başlatır, ham veri sonradan gerektiğinde
elinizde olur.

**CSV biçimi** (Settings > Export and files): sütunlar arasında virgül, noktalı virgül ya da sekme;
ondalık nokta ya da ondalık virgül (Türkçe ve Avrupa Excel'i için), bilimsel ya da düz sayılar,
4-12 anlamlı basamak, s, ms ya da µs cinsinden zaman ve sütunların üstünde osiloskobun ayarlarını
içeren `#` satırları. HUSBB'nin yazdığı her CSV bu biçimi izler - dışa aktarmalar, kayıtlar, log,
grafikler, Bode taramaları, spektrumlar - ve HUSBB bu biçimlerin hepsini geri okur (Open,
referanslar, figürler); ms, µs ya da mV ile adlandırılmış sütunlar saniye ve volt olarak okunur.

**Dışa aktarma**: Settings'te bir **export folder** seçin; sonra **E** veya Export düğmesi geçerli
görünümü tek tıkla kaydeder (PNG, CSV, WAV - Settings'te seçildiği gibi; FFT görünümleri CSV ile
birlikte spektrumlarını ya da harmoniklerini de kaydeder), adı
`HUSBB_DSO2D15_<tarih>_<saat>` olur (başı Settings'ten değiştirilebilir); bunu bildiren mesajda,
kaydedilen her dosyanın mesajında olduğu gibi, klasörü açan bir **Show in folder** bağlantısı
vardır. Export'un yanındaki ok Export menüsünü açar:

- **Image**: **Send to figure** (bölüm 11), ekranı PNG olarak kaydetme, **Report as PDF** (ekran,
  ayarlar ve ölçümler tek sayfada) ve **Copy screen**; **More images** altında yazdırma için ters
  renkli ekran ve **The DSO2D15's own screen** (osiloskobun kendi ekranının görüntüsü);
- **Data**: CSV ve TXT (Excel); **More formats** altında WAV, JSON, NumPy ve FFT görünümündeki
  izlerin spektrumu ya da harmonikleri CSV olarak (FFT görünümlerinde bu ikisi menünün kendisindedir);
- **Open export folder** ve **Export settings...**.

Dışa aktarılan her görüntünün üstünde başlık bandı, altında imza bulunur; ikisi de temanın
stilindedir (bölüm 11).

**Dosyanın içindeki bilgiler** (EXIF, XMP): PNG, SVG ve
PDF dosyaları kimin yaptığını içinde taşır - bugra ve github.com/bugragungoz, başlık, ne ölçüldüğü, tarih ve
HUSBB'nin deposu. Windows (Özellikler > Ayrıntılar), fotoğraf programları ve PDF okuyucular bunu
gösterir. Panoya kopyalanan görüntü yalnızca
resimdir, bu bilgileri taşımaz.

## 10. Grafikler

**Graphs** görünümü kayıtları yakından incelemek için bir çalışma alanıdır: bir, iki veya dört
grafik; her biri kendi kaynaklarıyla dalga şekli, spektrum, XY, histogram, ölçüm trendi veya
dağılım olabilir.

- Araçlar: **V** inceleme, **Z** kutu yakınlaştırma, **M** A ve B işaretleri, **N** not. Tekerlek x
  eksenini (Shift: y, Ctrl: ikisi) yakınlaştırır, sürüklemek kaydırır, **A** bütün grafikleri
  sığdırır, Backspace bir yakınlaştırmayı geri alır.
- A ve B işaretleri aralarındaki tabloyu gösterir: A ve B'deki değerler, B − A, min, max, ortalama,
  RMS, tepeden tepeye, σ, Δt ve 1/Δt.
- **C** izleri, sonraki kayıtları karşılaştırmak için bir anlık görüntü (snapshot) olarak saklar
  (kesikli çizilir).
- **Export** (ya da grafiğe sağ tık) seçili grafiği veya hepsini kaydeder: **PNG** (4K'ya kadar),
  **SVG**, **PDF** veya **CSV**; koyu veya açık, başlık, tarih ve istatistiklerle. Görüntüler bölüm
  11'deki figürler gibi, birim eksen başlığında bir kez yazılarak çizilir ve **Settings > Images and
  figures**'ta seçilen genişlik ve etiket boyutuyla basılır. **1920 wide, as high as needed** boyutu,
  tek görüntüdeki birkaç grafiğe o etiket boyutunun gerektirdiği yüksekliği verir. Pencere,
  görüntünün ve etiketlerinin kâğıtta ne kadar büyük olacağını yazar, çok küçükse uyarır.
- **To figure** (ya da grafiğin menüsündeki **Send to figure**) seçili grafiği göründüğü gibi Figure
  görünümünde açar: zoom'u, imleç olarak işaretleri, ok olarak notları, tablo olarak istatistikleri.
- Grafiğin menüsünde ayrıca logaritmik eksenler, temizleme ve **Copy as an image** vardır.

## 11. Raporlar için figürler

**Figure** görünümü bir kaydı rapora konacak bir grafiğe dönüştürür ve dışa aktarır.

**Figür oluşturma**

- **Send to figure** (ekranda sağ tık ya da Export menüsü) veya Figure görünümündeki **From screen**
  ekranda görüneni alır: izler ve referanslar, zoom, imleçler ve işaretler, tablodaki ölçümler o ana
  kadarki ortalama, en küçük ve en büyük değerleriyle ve osiloskobun ayarları.
- **Open** bir CSV ya da TXT dosyasını - bir dışa aktarma, kayıt, ölçüm logu ya da başka bir
  programın verisi - veya kaydedilmiş bir figürü (`.husbbfig`) açar. HUSBB'nin kendi
  harmonik dosyası, temel bileşenin yüzdesi olarak çubuklarla ve tabloda THD ile açılır. Farklı birimlerde sütunları
  olan bir dosyada (ölçüm logu gibi) ilk büyüklük kendi ekseninde gösterilir; diğerleri izler
  listesinde gizli olarak bekler.
- Bode görünümündeki **To figure** (ya da o görünüm açıkken Send to figure) bir frekans yanıtı
  figürü yapar: kazanç sol eksende, faz kendi sağ ekseninde, frekans on katlık dilimlerle; her
  -3 dB noktasında bir imleç; tepe, -3 dB noktaları ve paylar tabloda. FFT görünümündeki **Send to
  figure** spektrumu gösterdiği frekanslarla getirir: tepeleri etiketli noktalar (harmonikler
  adlarıyla: H1, H3...), bozulma değerleri (THD, SNR, SINAD, ENOB, SFDR) tabloda. Görünüm
  harmonikleri gösteriyorsa onların çubuk grafiğini yapar (aşağıda *Figürde harmonikler*).
- XY görünümündeki **Send to figure** CH2'yi CH1'e karşı çizer - bir Lissajous şekli, bir
  karakteristik eğri; bir voltun boyu yatayda ve düşeyde aynıdır. Graphs görünümündeki **To figure**
  seçili grafiği alır (bölüm 10).

**Bir veri dosyası nasıl açılır**: sütun adları eksenlerin ve izlerin adı olur - `Time (ms)` ve
`Vout (V)`, bir zaman ekseni ile volt cinsinden bir iz verir. İleri geri giden bir ilk sütun (bir
histerezis çevrimi, artan ve azalan yönde ölçülmüş bir diyot) noktalarını sırasıyla birleştiren bir
eğri olur. Yalnızca bazı satırlarında değer olan bir sütun - hesaplanan bir eğrinin yanında elle
ölçülmüş 24 nokta gibi - çizgisiz noktalarla çizilir.

**Bitmiş figüre yeni veri**: ölçüm bir kez daha yapıldığında figürü baştan hazırlamak gerekmez.
**Update** (**U** ya da Traces bölümündeki düğme) ekrandaki yeni kaydı eskisinin yerine koyar; Export
menüsündeki ve görünümlerin sağ tık menülerindeki **Update the figure** de aynı işi yapar. Spektrum,
harmonik, XY, Bode ya da Graphs figürü verisini kendi görünümünden alır; dosyadan açılmış bir figür o
dosyayı yeniden okur; Traces bölümündeki *Update* başka bir dosyayı da kabul eder. Başlık, notlar,
imleçler, adlar, renkler, boyut ve zoom olduğu gibi kalır. Ölçümler, ayar satırı, HUSBB'nin bulduğu
noktalar (-3 dB noktası, bir tepe) ve uydurulan eğriler yeni veriyi izler. Yeni veride bulunmayanlar
çıkarılır ve mesaj bunu söyler. Tek bir Ctrl+Z ya da mesajdaki **Undo** hepsini geri getirir.

**Ölçüm ve simülasyon**: **Add traces** (denetçideki Traces bölümünün sonunda ya da **File**
menüsünde) başka bir dosyanın izlerini figürün üstüne ekler; **Add the screen's traces** (**From
screen** menüsünde) o an ekranda olan kaydı ekler, önce-sonra karşılaştırması için. Bir LTspice
simülasyonu için dalga penceresinde *File > Export data as text* seçin ve o dosyayı ekleyin:
transient analizi gerilim ve akımlarını, AC analizi dB cinsinden kazancını ve fazını (Bode
figürünün iki ekseninde), `.step` simülasyonu her adım için bir iz verir. Eklenen her iz kendi
rengini alır; Scope stilinde en çok benzediği ölçülen izin ölçeğini ve konumunu kullanır;
simülasyon kesik çizgiyle çizilir. Hiçbir kısmı görünmüyorsa - örneğin 10 ms'den sonrası
kaydedilmiş bir simülasyon - ölçümle en iyi örtüştüğü zamana kendiliğinden kayar. İzin
ayarlarındaki **Shift** onu elle kaydırır (sürükleyin ya da 1.5m yazın), ok simgesi geri alır,
**Line up** en iyi yeri yeniden bulur.

**Eğri uydurma**: **Fit a curve** bir devrenin değerlerini ölçümünden okur. İzin ayarlarında, izin
üstündeki sağ tık menüsünde ve sayfanın üstündeki eğri düğmesinin altında (**C**) bulunur.

| Eğri | Verdiği |
|---|---|
| Exponential (üstel) | tek bir dolmanın ya da boşalmanın zaman sabiti τ, ilk ve son değeri; bunlardan köşe frekansı 1/(2πτ) ve yükselme ya da düşme süresi; gerilime karşı, bir diyot akımının artışı |
| Sine (sinüs) | genlik, frekans, faz ve ofset |
| Damped sine (sönümlü sinüs) | bir çınlama: frekansı, zaman sabiti, sönüm oranı ζ ve Q |
| Line, Parabola (doğru, parabol) | eğim ve ofset; bir karakteristikte direnç |
| Low-pass, High-pass, first order (birinci derece alçak, yüksek geçiren) | köşe frekansı ve kazanç |
| Low-pass, second order; Band-pass (ikinci derece alçak geçiren, bant geçiren) | f_0, Q, kazanç ve bant genişliği |
| Slope per decade (dekat başına eğim) | kazancın ne kadar dik düştüğü ya da yükseldiği, dB/dekat |

Filtreler ve eğim bir frekans ekseni (Bode çizimi) içindir; kazanca uydurulan bir filtre ona ait fazı
da çizer. Eğri, figürün gösterdiği kısma uydurulur; üstel eğri ise tek bir dolmaya ya da boşalmaya:
sağ tıkladığınız yerdekine. İki **zaman imleci** (X) başka bir kısmı işaretler, **Fit again** eğriyi
ona uydurur. Her değerin yanında standart hatası durur - 160.2 **±** 0.3 µs - yani noktaların
saçılmasının o değeri ne kadar belirsiz bıraktığı; osiloskobun kendi doğruluğu bunun üstüne gelir.
**R²**, eğrinin izdeki değişimin ne kadarını açıkladığını söyler; 1 hepsi demektir.

**On the figure**, okuyanın değerleri nerede bulacağını seçer: **Note** onları denklemle birlikte
eğrinin yanına, hiçbir izi örtmediği bir yere yazar (en iyi okunduğu yere sürükleyin); **Table** figürün
tablosuna ekler; **±** standart hatalarıyla verir. Eğri yeniden uydurulduğunda hepsi onu izler.

![Bir RC alçak geçirenin boşalmasına uydurulan üstel eğri, değerleri tabloda (demo modu)](figure-fit.png)

**Ölçümün üstünde kuram**: **Theory** (aynı menülerde ve **Add traces** altında) bir formül çizer: RC
dolma ve boşalma, girişinde kare dalga olan RC alçak geçiren, RL ve RLC basamak yanıtı, sinüs ve
doğrultulmuş sinüs; frekansa karşı RC ve RLC filtreler ve bir op-amp katı, kazanç ve faz birlikte;
bir karakteristikte direnç ve diyot. Kendi devrenizin değerlerini ilk satıra yazın, eğri siz
yazarken değişir:

```
R = 1.6k; C = 100n; V = 3.3
V*(1 - exp(-t/(R*C)))
```

**A formula of my own** boş başlar. Sayılar, birimiyle ya da birimsiz, `p n u m k M G` öneklerini alır
(`1.6k`, `100nF`, `2pi`); `+ - * / ^`, `sin cos tan atan exp ln log10 sqrt abs min max`, `pi`,
`step(t)` (0'dan önce 0, sonra 1), kare dalga için `sq(f*t)` ve desibel cinsinden oran için `db(x)`
vardır. Formülün altındaki satır, figürden neleri kullanabileceğini yazar: ekseni `t`, `f`, `v`, `i` ya da
`x` olarak, izleri `ch1` ve `ch2`, dosyadan açılan bir figürde `y1`, `y2` olarak - `(ch2 - ch1)/1.6k`,
ikisi arasındaki bir direncin akımıdır. **From, to** eğriyi bir kısımla sınırlar. Kaydedilen bir figür
formülü saklar ve eğriyi yeniden hesaplar.

**Figürde harmonikler**: harmonik görünümündeki **Send to figure** ya da **From screen** listesindeki
**Harmonics** bir çubuk grafiği yapar: kanalların çubukları yan yana, altlarında sıra numaraları, yer
oldukça üstlerinde değerleri (izin ayarlarında **Values over the bars**), tabloda THD, temel frekans,
onun RMS değeri ve ortalama. En güçlü harmonikler de tablonun satırlarıdır; **Table** bölümünden
açılana kadar gizli dururlar. İmleçler ve noktalar çubuklara oturur (n_A = 3).

Eğri düğmesi (**C**) burada bir dalganın nelerden oluşması gerektiğini listeler: doluluk oranıyla kare
dalga, yükselme payıyla üçgen, testere dişi, doğrultulmuş sinüs, RC alçak geçirenden geçmiş kare dalga
ya da sıra numarası `n` ile kendi formülünüz. Her çubuğun bitmesi gereken yeri bir çizgi işaretler;
doluluk oranı `D`, frekans `f1` ve birinci harmoniğin düzeyi, kurama en çok uyan ölçülmüş dalgadan
alınır. **Curve: Bars** ile kuram ölçümün yanında kendi çubukları olarak durur, bir çizgi seçilirse
zarf eğrisi olur.

Harmonik görünümünde **Limits** açıksa sınırlar figüre de geçer: her çubuğun üstünde bir çizgi,
tabloda neyin aştığını söyleyen bir satır. Eğri düğmesi çizgileri sonradan da ekler. Yeni kaydı izlerler
ve öbürleri gibi formüldürler: `en50160(n)` yüzde, `iec61000a(n)` amper olarak.

**From screen > Phasors** (ya da aramada *Phasor diagram*) CH1, CH2 ve MATH'in temel bileşenlerini ok
olarak çizer: boyu RMS değeri, açısı gerilime göre, iki kanal da gerilimse CH1'e göre fazıdır. Aşağı
bakan ok geridedir. Akım, adında yazan yuvarlak bir ölçekle çizilir (*1 A as 50 mV*). Tabloda o
frekanstaki empedans durur: |Z|, açısı, direnç R, reaktans X ve R'ye seri olarak onu veren L ya da C.
MATH `ch1-ch2` iken bir RC ya da RL devresinin üç gerilimi üçgenini kapatır. İzler aynı frekansla
tekrarlanmalıdır.

Çubukların yüksekliği **W** iken figür her harmoniğin taşıdığı gücü gösterir; tablosunda P, S, güç
faktörü, cos φ ve iki THD bulunur.

![Bir kare dalganın RC alçak geçirenden önceki ve sonraki harmonikleri, ikisinin de kuramıyla (demo modu)](figure-harmonics.png)

**Sayfada** (araçlar üstte; tuşlar parantez içinde)

- **Select** (V) seçer ve taşır; **Zoom** (Z) bir kutu çizer. Tekerlek imlecin olduğu yerde
  yakınlaştırır, sağ ya da orta tuş kaydırır, **F** bütün kaydı yeniden gösterir.
- **Text** (T), **Arrow** (A), **Line** (L), **Box** (R), **Ellipse** (O) ve **Highlight** (H)
  dalga biçiminin üzerine yerleşir; zoom yapınca onunla birlikte kalırlar. Bir metin kendi kutusunda
  durur (**Text on a box**); kenarı ince gri ya da metnin renginde olur (**Coloured edge**).
  Okun ucu bir ize, tepeye ya da çukura yaklaşınca ona yapışır (Ctrl: yapışmaz). Highlight kendi
  aralığını gölgeler, içindeki **izleri renklendirir** (**Colour the traces**) ya da ikisini birden
  yapar. Hepsinin tam zamanı ve seviyesi panelde yazar, elle de girilir.
- **Eğriler** (C): bir ize uydurulan eğri ya da bir kuram (yukarıda).
- **Cursor X** (zaman) ve **Cursor Y** (seviye) imleçleri. **Value at the axis** değeri, çizginin
  ekseni kestiği yerde bir etikete yazar; isterseniz adıyla (τ = 160 µs). Okuma kutusu onları ders kitaplarındaki gibi
  adlandırır: t_A, t_B, Δt ve 1/Δt, V_A, V_B ve ΔV, frekansta f_A, f_B ve Δf; her zamanın yanında bütün
  izlerin oradaki değeri vardır (*Fit*, uydurulmuş eğridir). Hantek görünümünde osiloskobun AX, BX ve
  1/|dX| yazımı kalır.
- **Takip noktası** (D) bir izi takip eder ve değerini gösterir - **Peak** ve **Trough** onu yakındaki
  en yüksek ya da en alçak noktaya taşır. Ona bir **ad** verin (Vmax, H3, -3 dB), etiketinde yazar.
  Etiket, izleri örtmeyeceği yeri kendisi arar; başka yere koymak için sürükleyin, **Place the label
  automatically** seçimi yine ona bırakır. XY eğrisinde etiket bir nokta olarak yazılır:
  (0.50 V, 1.17 V). **Lines to the axes** noktadan zaman eksenine ve kendi genlik eksenine kesikli
  çizgiler indirir, iki değeri de eksenlere yazar; ders kitaplarındaki gibi.
- **Ölçü oku** (M): bir izin bir noktasından ötekine sürükleyin. Yatayda ok aradaki zamanı (Δt),
  dikeyde seviye farkını (ΔV) yazar. Uçları bir tepeye, bir çukura, izin kendisine ya da bir izin öteki
  ucun yüksekliğine geldiği yere yapışır; yani kenardan kenara ölçmek tek sürüklemedir (Ctrl basılıyken
  hiçbir şeye yapışmaz). Bir kenara **tıklamak** oradan başlayan periyodu ölçer. Bir **ad** yazın - T,
  t_r, V_{pp} - ve T = 1.000 ms diye okunur; **Frequency too** 1/T'yi ekler. İzin üstündeki uç orada
  kalır, değer yeni veriyi (U) izler. Oku izden uzaklaştırmak için kendisini ya da yazısını sürükleyin,
  noktalara ince çizgiler iner; başka bir şey ölçmek için bir ucunu sürükleyin.
- **Büyütülmüş ayrıntı** (I): bir kenarın, bir çınlamanın, bir bozulmanın üzerine kutu çizin; o parça
  çizimin üstünde, en az şeyi örttüğü yerde, kendi sayılarıyla bir pencerede daha büyük çizilir.
  Çerçeve ve pencere ayrı ayrı taşınır ve boyutlanır; **As high as the traces** çerçeveyi izlerin
  yüksekliğine uydurur.

![Ölçülmüş bir periyot ve tepeden tepeye değer, bir pencerede büyütülmüş kenar (demo modu)](figure-detail.png)

- **Hizalama**: sürüklenen bir yazı, kutu ya da pencere, kenarı ya da ortası bir başkasıyla veya çizimin
  ortasıyla aynı hizaya gelince yakalanır ve ince bir çizgi bunu gösterir. Çizgi ve oklar yatay ya da
  dikey olunca yakalanır. Ctrl hepsini serbest bırakır.
- Ctrl+Z ve Ctrl+Y her değişikliği geri alır ve yineler; Delete seçileni siler, Ctrl+D çoğaltır, ok
  tuşları taşır (Shift: daha uzağa).

**Denetçi** (sağda)

Kapalı bölümler başlıklarına tıklayınca açılır.

- **Figure**: başlık ve alt başlık; stil - **Scope** (sekiz bölme, osiloskoptaki gibi her iz kendi
  ölçeği ve konumunda) ya da **Plot** (izlerin birimlerinde düz eksenler); **mürekkep** (**Ink**,
  aşağıda *Siyah-beyaz*) ve tema (uygulamadaki gibi ya da başka bir tema); boyut.
- **Page and text**: piksel sayısı, baskıdaki genişlik ve etiketlerin boyutu (aşağıda *Baskı için*);
  yazı tipi (**Sans**, ya da Times ile dizilmiş
  raporlar için Times New Roman genişliklerinde **Serif**); ızgara; başlık bandındaki kaynak ve imza. **Save as
  default** yeni figürleri bu ayarlarla başlatır, **Use default** yeni figürlerin ayarlarını bu figüre
  verir; böylece bir rapordaki bütün figürler aynı görünür.
- **Traces**: her iz için bir satır - göz simgesi onu gösterir ya da gizler, adı değiştirilebilir, ok
  geri kalanı açar: renk, çizgi, noktalar, kalınlık, eğri, **Filled to zero** (izin altında açık bir
  dolgu), Scope stilinde volt/bölme ve konum, Plot stilinde **eksen** (**Axis**: Left ya da Right).
- **Table**: her satır için bir çizgi. Adın ya da değerin üstüne yazın, satırı renk işaretinden tutup
  başka yere sürükleyin, göz simgesiyle bir ölçümü dışarıda bırakın. **Add a row** kendi satırınızı
  ekler: bir elemanın değeri, beklenen sonuç, ölçümün ondan ne kadar saptığı. **Measure** (burada ve
  her izin yanında) her izde ölçer, simülasyondan ya da dosyadan gelende de: tepeden tepeye değeri,
  RMS'i, frekansı, yükselme süresini vb. işaretleyin. Değerler izin tamamınındır ve verisini izler.
- **Legend and read-outs**: lejantın, imleç okumasının ve tablonun yeri (en uygun yer, bir köşe,
  çizimin yanı ya da altı - ya da sürükleyin), tablonun ortalama, en küçük ve en büyük sütunları ve
  osiloskobun ayar satırı. En uygun yer, hiçbir izi ve notu örtmeyen bir köşedir; öyle bir köşe yoksa
  lejant çizimin altında bir satır, okuma da orada yassı bir şerit olur.
- **Axes** (Plot stili): adları, birimleri ve sınırları; logaritmik frekans ya da dikey eksen; başka
  birimdeki izler için, sol eksenin ızgara çizgilerine oturan bir sağ eksen; XY eğrisinde ise
  **Equal scales**: zoom yapılsa da sınırlar yazılsa da daire yuvarlak, ızgara kare kalır.

**Bir sayfada birkaç figür**: **File** menüsündeki *Page of panels...* figürleri yan yana ya da alt alta,
tek bir şeklin (a), (b), ... panelleri olarak, tek başlık bandı ve tek imzayla bir sayfaya koyar. *Add
to the page of panels* açık figürü sayfaya ekler; sonra bir başkasını hazırlayıp onu da ekleyin, ya da
*From files...* ile kayıtlı figürleri ve veri dosyalarını alın. Sayfa ilk panelin renklerini ve yazı
tipini kullanır; tablolar ve osiloskop ayarları dışarıda bırakılabilir, etiketler genişliğin izin
verdiği ölçüde ayarlanan boyda basılır. Bir panel düzenleyicide açılıp geri konabilir. **Save page...** sayfayı bütün
figürleriyle tek bir `.husbbpage` dosyası olarak saklar, **Open page...** (ya da HUSBB menüsündeki
*Open*) geri getirir; *Page before* açılan sayfanın yerini aldığı sayfaya döner. Kaydedilmeyen
sayfa HUSBB kapanınca kaybolur.

**Şekil altı yazısı**: Export menüsündeki *Copy caption*, figürün altına konacak yazıyı panoya koyar:
başlığı, ölçekleriyle izler ve tablodaki değerler.

**Birimler**: *In the title* (Axes bölümünde) birimi bir kez, eksen başlığında yazar - 0.5, 1.0, 1.5
üstünde "Time (ms)" - dergilerin ve SI kurallarının istediği gibi; *On the labels* onu osiloskoptaki
gibi her sayının yanına koyar.

**Alt ve üst simgeler**: figürün her metninde `_` kendinden sonrakini alta, `^` üste alır; birden çok
karakter için süslü parantez kullanın: `V_out`, `f_c`, `R_1C_1`, `10^-6`, `V_{CE(sat)}`,
`e^{-t/τ}`; iç içe de olur: `e^{-t/τ_1}`. Düz `_` ya da `^` için `\_` ya da `\^` yazın. Metin alanının
sonundaki **Ω**, örnekleriyle birlikte bir simge paleti açar (µ, Ω, °, τ, φ, ω, ±, ≈, √, ∥, →...).

**Çizgiler ve noktalar**: bir iz düz, kesikli, noktalı ya da nokta-çizgi olabilir ya da çizgisiz;
üstüne içi dolu ya da boş, istenen boyda daire, kare, üçgen, baklava, çarpı, artı ya da kısa çizgi
konabilir.
*Auto* düz çizgi çizer ve az sayıda, birbirinden uzak örneklere birer nokta koyar. Seçilen bir şekil
kısa bir tablonun her örneğini işaretler, uzun bir kayıtta çizgi boyunca eşit aralıklarla durur.

**Siyah-beyaz**: **B** tuşu ya da denetçideki **Ink**, figürü beyaz
kâğıt üzerinde siyah mürekkebe çevirir - bir dergi, bir tez ya da renksiz bir yazıcı için - ve geri
döndürür. İzler artık çizgileriyle ayrılır: düz, kesikli, nokta-çizgi, noktalı, sonra aynıları gri.
Desenin seçilemeyeceği gürültülü ya da sık bir iz düz siyah ya da gri olur; az örnekli izlere kendi
işaretleri konur; içi dolu izler (iki kanalın histogramı gibi) gri bir tonla ya da taramayla ayrılır;
Scope stilinde kendi bantlarında duran izlerin hepsi siyahtır, numaralarıyla ayrılırlar. PNG bu
durumda gri tonlu bir görüntüdür, PDF'te hiç renk yoktur. Renkler kaybolmaz: bir tık daha onları geri
getirir.

**Örnekler arasındaki eğriler**: **As sampled** düz çizgiler çizer. **Sin(x)/x** örneklerden geçen
bant sınırlı eğriyi çizer, osiloskobun hızlı bir kayıtta yaptığı gibi; periyot başına az örneği olan
bir sinüs yuvarlak görünür. **Smoothed** seçilen sayıda örnek üzerinden ortalama alır: 8-bit
basamakları ve gürültü kaybolur, genişledikçe kenarlar yuvarlaklaşır. **Bars** sıfırdan her örneğe bir
çubuk çizer, harmonik ya da sayım gibi miktarlar için; birkaç izin çubukları yan yana durur. Değerler,
imleçler ve noktalar her zaman örneklerin kendisini okur.

**Baskı için**: **Size** ayarını figürün gideceği yere göre seçin - **Page width** (16 cm, bir A4
sayfasının yazı genişliği), **Medium** (12 cm), **Column** (8,5 cm, iki sütunlu makaleler için) ya da
**Slide** - veya **Printed** (*Page and text* altında) ile başka bir genişlik verin. **Labels**, eksen etiketlerinin kâğıttaki
boyutudur, punto cinsinden: sayfa genişliğindeki bir figürde başlangıçta 7 pt, daha küçük bir
figürde 6 pt; ikisi de 11-12 puntoluk bir metnin yanına yakışır, 8 pt daha uzaktan okunur. Sizin
seçtiğiniz boyut, sayfayı değiştirince de aynı kalır. Notların yazısı da punto ile ayarlanır. Dışa
aktarılan PNG, SVG ve PDF bu genişliği taşır; figürü geldiği boyutta bırakırsanız etiketler
seçtiğiniz boyutta çıkar. (Yarı genişliğe küçültülürse 7 pt, 3,5 pt olur.)

Etiketler sayfaya göre büyük olduğunda figür hiçbir şey üst üste binmesin diye adım adım yer açar:
tablo önce ortalama, en küçük ve en büyük sütunlarını bırakır, sonra gruplar halinde çizimin altına
geçer ya da küçülür; lejant çizimin altına iner ya da ayar satırına geçer, o satır CH1 ve CH2'yi
adlarıyla yazar; ayar satırı biraz küçülür, ikinci satıra geçer ya da hiç konmaz; eksen etiketleri
seyrekleşir; uzun bir başlık alt satıra kayar. Denetçi neyin yer açtığını söyler - daha büyük bir
sayfa ya da daha küçük etiketler ona yer bırakır.

**Kaydetme**: **Export** PNG (1x, 2x ya da 4x), SVG ya da PDF yazar. SVG de PDF de vektöreldir, baskıda
keskindir: gerçek metni ve gömülü yazı tipleriyle PDF, LaTeX (`\includegraphics`) içindir; SVG ise
Word için. SVG'deki metin şekil olarak çizilir, böylece her bilgisayarda aynı görünür; Settings'teki
**Text in SVG files** onu Inkscape ya da Illustrator'da düzenlenebilecek metin olarak bırakır.
**Copy** (Ctrl+C) görüntüyü panoya koyar; **E** tek tuşla dışa aktarma klasörüne bir PNG kaydeder;
**Save** (Ctrl+S) figürü daha sonra değiştirmek üzere `.husbbfig` dosyası olarak saklar.

**Başlık bandı ve imza**: dışa aktarılan her görüntü - figürler, ekran, grafikler, Bode çizimleri ve
osiloskobun kendi ekranı - üstte bir bant (*HUSBB HantekUSBBridge* ve kaynak) ve altta bir bant
(solda *bugra*, sağda *github.com/bugragungoz*) alır; ikisi de temanın stilindedir. Başlık bandı
her zaman vardır; imza **Settings > Images and figures**'tan ya da tek bir figür için denetçisinden
kapatılabilir.

![Figure görünümü: not, ok, iki zaman imleci ve bir takip noktasıyla bir kayıt (demo modu)](screenshot-figure.png)

## 12. Frekans yanıtı (Bode)

**Bode** görünümü dahili üreteci frekans üzerinde tarar ve bir devrenin kazancını ve fazını ölçer.

1. Üreteç çıkışını devrenin girişine ve giriş kanalına, devrenin çıkışını diğer kanala bağlayın
   (panel hangisi olduğunu gösterir). DC öngerilimli bir devre için AC kuplaj kullanın.
2. **Start** ve **Stop** frekanslarını, onluk başına **Points** sayısını (5-50) ve **Amplitude**
   değerini ayarlayın; **Auto range** her frekansta V/div'i sinüs ekranı dolduracak şekilde ayarlar,
   **Average** her frekansta birkaç kayıt alır.
3. **Start sweep**. Time/div ve V/div frekansı izler.

Sonuç; kazanç (dB) ve faz (°) grafiklerini −3 dB bant genişliği, tepe ve çizimde ok olarak gösterilen
kazanç ve faz paylarıyla verir; **Save image** (PNG, SVG ya da PDF) ve **Save CSV** bunları kaydeder,
**To figure** çizimi Figure görünümünde açar (bölüm 11).

## 13. Geçti/kaldı testleri: limitler ve maskeler

**Limits** (Measure sekmesi veya bir satıra sağ tık > Set limits...): bir ölçüme alt ve/veya üst
limit verin (`1.5k`, `20m`, `3.3` gibi değerler; boş alan limit yok demektir). Limiti olan bir ölçüm
limit dışındaysa veya ölçülemiyorsa kayıt kalır. **When a record fails** ile HUSBB bip sesi
verebilir, osiloskobu durdurup kaydı tutabilir, kaydı (CSV) ve ekranı (PNG) kaydedebilir, kalan
değerleri günlüğe (CSV) yazabilir; dosyalar dışa aktarma klasörüne gider. Tablo her limiti ve kaç
kaydın o limitten kaldığını gösterir; ekrandaki bir etiket de kalanları sayar.

**Mask test** (Measure sekmesi): **Make from CH1** (veya CH2, MATH) ekrandaki izin çevresinde,
**Tolerance X** (kenarların zamanda kaymasına izin verir) ve **Tolerance Y** (seviyenin kaymasına
izin verir) kadar genişletilmiş bir bant oluşturur; ikisi de bölme (division) cinsindendir. Bandın
dışına çıkan kayıtlar kalır; bandın dışındaki örnekleri kırmızı gösterilir. **On failure: stop and
hold** kalan kaydı tutar. Maskeler dosya olarak kaydedilip yüklenebilir.

## 14. Uzaktan kontrol

Betikler (Python, MATLAB, LabVIEW, bir test sıralayıcı), HUSBB osiloskoba bağlıyken onu TCP
üzerinden SCPI tarzı komutlarla yönetebilir: ölçümleri ve dalga şekillerini okumak, ayarları
değiştirmek, dosya kaydetmek. **Settings > Remote control** ile açın, oradaki örneği (Python, MATLAB
veya PyVISA) bir dosyaya kopyalayıp çalıştırın: CH1'in frekansını ve tepeden tepeye değerini yazar.
Yalnızca bu bilgisayardan bağlantı kabul eder. Komutlar için [REMOTE.md](REMOTE.md), örnek bir betik için
[examples/remote.py](../examples/remote.py) dosyasına bakın.

## 15. Sorun giderme

**"No VISA library"** - Keysight IO Libraries Suite veya R&S VISA kurun (açılış ekranında bağlantısı
vardır); HUSBB kurulumdan birkaç saniye sonra onu bulur, yeniden başlatmak gerekmez.

**Osiloskop bulunamıyor** - arka USB portunu kullanın; Aygıt Yöneticisi'nde osiloskobun *USB Test
and Measurement Devices* altında olup olmadığına bakın; osiloskopla konuşan diğer programları
(örneğin Hantek'in kendi yazılımını) kapatın.

**DSO2D15 sürekli bağlantıdan düşüyor** - yalnızca USB 3 portu olan dizüstü bilgisayarlarda
osiloskop 30 saniye ile 5 dakika arasında bağlantıdan düştü (Windows, Kernel-PnP olay 1010
kaydeder). Bilgisayarla osiloskop arasına takılan basit bir USB 2.0 hub sorunu çözdü.

**Osiloskobun tuşları çalışmıyor** - live link açıkken HUSBB osiloskobu kontrol eder. **Live link**
anahtarını kapatın; tuşlar yaklaşık 5 saniye sonra açılır.

**Saniyede yalnızca yaklaşık 1,5 kayıt** - DSO2D15 kayıtlarını USB üzerinden bu hızda gönderir. Bir
kaydı yakından incelemek için **Hold** ve geçmişi, sinyali zaman içinde daha iyi görmek için
**Average** veya **Envelope** kullanın.

**Bir ölçüm "--" gösteriyor** - kayıtta sinyalden yeterince yok: periyot için iki kenar, genişlik için
bir darbe gerekir. Time/div'i değiştirin ya da HUSBB'nin ekranda ne bulduğunu görmek için satırın
üzerine gelin.

**Çözümleme hiçbir şey göstermiyor** - protokol ayarlarını ve çözümlenen hattı kontrol edin; daha
hızlı bir time/div seçin (bit başına örnek az olduğunda listenin üstündeki not bunu söyler); 1-Wire
için reset darbesinde tetikleyin.

**Windows SmartScreen açılışta soru soruyor** - HUSBB kod imzalı değildir: *Ek bilgi* > *Yine de
çalıştır*.

**Pencere siyah ya da program açılışta kapanıyor** - ekran kartı sürücüsü. HUSBB Direct3D 12
kullanır, olmazsa Vulkan'a geçer; Vulkan'ı zorlamak için `WGPU_BACKEND=vulkan` ortam değişkenini
ayarlayın.

## 16. Tuşlar ve fare

| | |
|---|---|
| Space / S | run-stop / single (osiloskopta) |
| H, ← / → | dondur, geçmişte gez |
| E | dışa aktar (Grafikler: seçili grafik PNG olarak) |
| F11 | tam ekran |
| F | sonraki görünüm (zaman, zaman + FFT, FFT, XY, grafikler, Bode) |
| Esc | canlıya dön, ölçüm seçimini kaldır, zoom'u sıfırla |
| Delete | seçili ölçümü kaldır |
| F1 | tüm tuşlar ve fare işlemleri |
| Ctrl+K | komut bul ve çalıştır |
| Ctrl+O / Ctrl+, | dosya aç (oturum, ayar dosyası, figür, CSV) / Ayarlar |
| Ctrl+Z | son değişikliği geri al: ekranda sürüklenen ayar, otomatik ayar, kaldırılan ya da taşınan ölçüm, kaldırılan işaret |
| Ctrl + / Ctrl - / Ctrl 0 | arayüzü büyüt / küçült / %100 |
| 1, 2, M, T, ▼ sürükle | izi, tetik seviyesini, tetik konumunu kaydır |
| Tekerlek, sürükleme | zamanda zoom ve kaydırma (spektrumda frekans; Shift+tekerlek: dB ölçeği) |
| Çift tık / sağ tık | işaretçi ekle / sil ya da ekran menüsünü aç |
| Grafikler: V Z M N | inceleme, kutu zoom, A/B işaretçileri, not |
| Grafikler: A, Backspace, Delete, C | hepsini sığdır, zoom'u geri al, işaretçi ve notları sil, anlık görüntü |
| Grafikler: tekerlek, Shift / Ctrl + tekerlek | x, y ya da ikisini zoomla; grafik menüsü için sağ tık |
| Harmonikler: tekerlek, çubuğa tık | küçükleri büyüt; ona kadarkilerin toplamını izin üstüne çiz |
| Figür: V Z, T A L R O H, X Y D, M I | seç, zoom kutusu; yazı, ok, çizgi, kutu, elips, aralık; imleçler, takip noktası; ölçü oku, büyütülmüş ayrıntı |
| Figür: C, U | eğri uydur ya da kuram çiz; figüre yeni veri koy |
| Figür: F, B, E, Ctrl+S | tüm kayıt, siyah-beyaz ve geri, PNG kaydet, figürü kaydet |
