> [!WARNING]
> **La v0.4.0 todavía no se ha probado con un osciloscopio real.** La versión anterior, [v0.3.0](https://github.com/bugragungoz/HUSBB/releases/tag/v0.3.0), la probé un poco con mi propio DSO2D15. La nueva solo ha pasado las pruebas automáticas y se ha usado en modo demo, así que compara los valores importantes con la pantalla del osciloscopio. Si algo no funciona, vuelve a la v0.3.0 y abre un issue.

<p align="center">
  <img src="assets/icon.svg" width="96" alt="Logo de HUSBB: una onda senoidal verde en una pantalla de osciloscopio oscura">
</p>

<h1 align="center">HUSBB</h1>
<p align="center"><b>Hantek DSO2D15 USB Bridge</b> - el DSO2D15 en tu PC: los dos canales en vivo, analizados con la potencia del portátil.</p>

<p align="center">
  <a href="README.md">English</a> |
  <a href="README.tr.md">Türkçe</a> |
  <a href="README.zh-CN.md">简体中文</a> |
  <a href="README.ja.md">日本語</a> |
  <a href="README.de.md">Deutsch</a> |
  <b>Español</b> |
  <a href="README.ru.md">Русский</a>
</p>

<p align="center"><a href="https://github.com/bugragungoz/HUSBB/releases"><b>Descargar</b></a> · <a href="docs/MANUAL.md">Manual (en inglés)</a> · <a href="docs/FEATURES.md">Todas las funciones (en inglés)</a> · <a href="CHANGELOG.md">Cambios (en inglés)</a></p>

![HUSBB: CH1 y CH2, cursores de tiempo, tabla de mediciones con estadísticas (modo demo)](docs/screenshot-scope.png)

HUSBB es una aplicación de Windows para el osciloscopio **Hantek DSO2D15**. Muestra los dos canales en vivo por USB, los
analiza en el PC y los convierte en figuras para informes, sin el software de Hantek. Está escrita solo para el
DSO2D15.

## Funciones

- **Pantalla en vivo:** los dos canales de la misma adquisición, unos 1,5 registros por segundo (el límite USB del osciloscopio); canales, base de tiempo y disparo desde el PC.
- **Figuras para informes:** textos, flechas, cursores, detalles ampliados, curvas ajustadas y teoría; PNG, SVG y PDF.
- **Mediciones:** 40 por canal con estadísticas, tendencias, límites y máscaras de pasa/no pasa.
- **Espectro y armónicos:** FFT, THD y armónicos en barras como en un analizador de potencia.
- **Grabación:** horas de registros en un solo archivo, que se abre sin el osciloscopio; importación y exportación CSV.
- **Diagrama de Bode:** ganancia y fase, barridas con el generador incorporado.
- **Generador:** todas sus formas de onda y un editor para las tuyas.
- **Decodificación:** UART, I2C, SPI, CAN, LIN y 1-Wire.

| Editor de figuras | Armónicos |
|---|---|
| ![Editor de figuras](docs/screenshot-figure.png) | ![Armónicos](docs/figure-harmonics.png) |

## Instalación

1. Descarga **uno** de estos archivos de [Releases](https://github.com/bugragungoz/HUSBB/releases): `HUSBB-0.4.0-x64.msi` (instalador) o `HUSBB-0.4.0.exe` (portátil, sin instalación).
2. Instala una VISA si no la tienes: Keysight IO Libraries o R&S VISA. Si falta, HUSBB muestra un enlace.
3. Conecta el puerto USB **trasero** del osciloscopio a un PC con Windows 10 u 11 de 64 bits y abre HUSBB.
4. HUSBB no está firmado. Si SmartScreen pregunta: **Más información** > **Ejecutar de todas formas**.

Si la conexión se corta a menudo, pon un hub USB 2.0 sencillo en medio; en mi portátil eso lo solucionó. Más en
[el manual](docs/MANUAL.md#15-troubleshooting).

## Desarrollo

Con [Rust](https://rustup.rs) (stable):

```bash
cargo run --release -- --demo   # osciloscopio simulado, sin hardware
cargo test                      # pruebas
```

Instalador, opciones de línea de comandos y estructura del código: [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md). El protocolo USB: [docs/PROTOCOL.md](docs/PROTOCOL.md). Control desde scripts: [docs/REMOTE.md](docs/REMOTE.md). (Todo en inglés.)

## Cómo se hizo

Hecho con Claude Opus 5.5 y 5.6. El protocolo se obtuvo analizando el archivo de actualización de firmware del osciloscopio
y el software de PC de Hantek; no se modificó el firmware del osciloscopio. Gracias a [phmarek/hantek-dso2000](https://github.com/phmarek/hantek-dso2000) y al hilo de [EEVblog](https://www.eevblog.com/forum/testgear/hantek-dso2x1x-models-master-thread/) por el
trabajo previo; [todos los créditos](docs/DEVELOPMENT.md#credits). Sin relación con Hantek.

## Licencia

[MIT](LICENSE)
