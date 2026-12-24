> [!WARNING]
> **v0.4.0 henüz gerçek bir osiloskopta test edilmedi.** Önceki sürüm olan [v0.3.0](https://github.com/bugragungoz/HUSBB/releases/tag/v0.3.0)'ı kendi DSO2D15'imde biraz denemiştim. Yeni sürüm ise şimdilik yalnızca otomatik testlerden geçti ve demo modunda denendi; önemli değerleri osiloskobun kendi ekranıyla karşılaştırın. Bir şey çalışmazsa v0.3.0'a dönün ve bir issue açın.

<p align="center">
  <img src="assets/icon.svg" width="96" alt="HUSBB logosu: koyu osiloskop ekranında yeşil bir sinüs dalgası">
</p>

<h1 align="center">HUSBB</h1>
<p align="center"><b>Hantek DSO2D15 USB Bridge</b> - DSO2D15 bilgisayarınızda: iki kanal canlı, laptopun gücüyle analiz edilmiş.</p>

<p align="center">
  <a href="README.md">English</a> |
  <b>Türkçe</b> |
  <a href="README.zh-CN.md">简体中文</a> |
  <a href="README.ja.md">日本語</a> |
  <a href="README.de.md">Deutsch</a> |
  <a href="README.es.md">Español</a> |
  <a href="README.ru.md">Русский</a>
</p>

<p align="center"><a href="https://github.com/bugragungoz/HUSBB/releases"><b>İndir</b></a> · <a href="docs/MANUAL.tr.md">Kullanım kılavuzu</a> · <a href="docs/FEATURES.tr.md">Tüm özellikler</a> · <a href="CHANGELOG.md">Değişiklikler</a></p>

![HUSBB: CH1 ve CH2, zaman imleçleri, istatistikli ölçüm tablosu (demo modu)](docs/screenshot-scope.png)

HUSBB, **Hantek DSO2D15** osiloskobu için bir Windows uygulaması. İki kanalı USB üzerinden canlı gösterir,
bilgisayarda analiz eder ve rapora hazır figürlere dönüştürür; Hantek'in kendi yazılımına gerek kalmaz. Yalnızca
DSO2D15 için yazıldı.

## Özellikler

- **Canlı ekran:** aynı andan iki kanal, saniyede yaklaşık 1,5 kayıt (osiloskobun USB sınırı); kanal, zaman tabanı ve tetik ayarı bilgisayardan.
- **Rapor figürleri:** yazı, ok, imleç, büyütülmüş ayrıntı, eğri uydurma ve kuram; PNG, SVG ve PDF.
- **Ölçümler:** kanal başına 40 ölçüm; istatistik, trend, limitler ve geçti/kaldı maskesi.
- **Spektrum ve harmonikler:** FFT, THD ve enerji analizöründeki gibi çubuklarla harmonikler.
- **Kayıt:** saatlerce kayıt tek dosyada, osiloskop olmadan yeniden açılır; CSV içe ve dışa aktarma.
- **Bode çizimi:** dahili jeneratörle taranan kazanç ve faz.
- **Jeneratör:** bütün dalga şekilleri ve kendi dalganız için bir düzenleyici.
- **Çözümleme:** UART, I2C, SPI, CAN, LIN ve 1-Wire.

| Figür düzenleyici | Harmonikler |
|---|---|
| ![Figür düzenleyici](docs/screenshot-figure.png) | ![Harmonikler](docs/figure-harmonics.png) |

## Kurulum

1. [Releases](https://github.com/bugragungoz/HUSBB/releases) sayfasından **birini** indirin: `HUSBB-0.4.0-x64.msi` (kurulum) ya da `HUSBB-0.4.0.exe` (taşınabilir, kurulum istemez).
2. Bilgisayarda VISA yoksa kurun: Keysight IO Libraries ya da R&S VISA. Eksikse HUSBB bağlantısını gösterir.
3. Osiloskobun **arka** USB portunu 64 bit Windows 10 ya da 11 yüklü bilgisayara bağlayıp HUSBB'yi açın.
4. HUSBB imzalı değil. SmartScreen sorarsa **Ek bilgi** > **Yine de çalıştır**.

Bağlantı sürekli kopuyorsa araya basit bir USB 2.0 hub koyun; benim laptopumda sorunu bu çözdü. Diğer sorunlar için
[kılavuzun 15. bölümü](docs/MANUAL.tr.md).

## Geliştirme

[Rust](https://rustup.rs) (stable) ile:

```bash
cargo run --release -- --demo   # simüle osiloskop, cihaz gerekmez
cargo test                      # testler
```

Kurulum paketi, komut satırı seçenekleri ve kod düzeni: [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md). USB protokolü: [docs/PROTOCOL.md](docs/PROTOCOL.md). Betiklerle kontrol: [docs/REMOTE.md](docs/REMOTE.md). (Üçü de İngilizce.)

## Nasıl yapıldı

Claude Opus 5.5 ve 5.6 ile geliştirildi. Protokol, osiloskobun firmware güncelleme dosyası ve Hantek'in PC yazılımı
incelenerek çıkarıldı; osiloskobun firmware'ine hiçbir şey yazılmadı. Önceki çalışmalar için [phmarek/hantek-dso2000](https://github.com/phmarek/hantek-dso2000) ve [EEVblog](https://www.eevblog.com/forum/testgear/hantek-dso2x1x-models-master-thread/)
başlığına teşekkürler; [tüm teşekkürler](docs/DEVELOPMENT.md#credits). Hantek ile bir bağı yoktur.

## Lisans

[MIT](LICENSE)
