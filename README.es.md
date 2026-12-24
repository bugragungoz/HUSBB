> [!NOTE]
> **Aún sin probar en el osciloscopio:** [0.4.0](https://github.com/bugragungoz/HUSBB/releases/tag/v0.4.0) es una versión preliminar. Supera las pruebas automáticas y funciona en modo demo, pero todavía no se ha probado con un DSO2D15 real. La descarga de abajo es la 0.3.0.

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

<p align="center"><a href="https://github.com/bugragungoz/HUSBB/releases/latest"><b>Descargar HUSBB</b></a> · <a href="docs/MANUAL.md">Manual de usuario (en inglés)</a></p>

![HUSBB: CH1 y CH2, cursores de tiempo, tabla de mediciones con estadísticas (modo demo)](docs/screenshot-scope.png)

HUSBB es una aplicación nativa de Windows (Rust, egui sobre wgpu) para el osciloscopio **Hantek
DSO2D15**. Lee los dos canales de la misma adquisición por USB, los dibuja como el osciloscopio y
luego hace lo que el osciloscopio no puede: análisis espectral y de armónicos, un canal matemático,
estadísticas y tendencias de las mediciones, un historial de registros que se puede recorrer,
grabación continua y figuras listas para un informe, con curvas ajustadas, sin el software de PC de
Hantek. Está escrita para el DSO2D15 y solo se ha probado con él.

<p align="center">
  <img src="docs/figure-fit.png" width="49%" alt="Figura hecha con HUSBB: la descarga de un filtro RC paso bajo con una exponencial ajustada y su constante de tiempo en la tabla">
  <img src="docs/figure-harmonics.png" width="49%" alt="Figura hecha con HUSBB: los armónicos de una onda cuadrada antes y después de un filtro RC paso bajo, en barras, con la teoría">
</p>

## Por qué existe

Con el firmware **3.0.1 (2025-04-18)**, el propio software de PC de Hantek para el DSO2D15 no
muestra nada: pide `PRIVate:WAVeform:DATA:ALL?`, a lo que este firmware ya no responde. El comando
documentado `:WAVeform:DATA:ALL?` sí responde, pero con los dos canales encendidos envía un mismo
canal dos veces.

La ingeniería inversa del firmware del DSO2D15 sacó a la luz `:WAVeform:DATA:DISP?`: todos los
canales encendidos, cada uno desde su propio búfer de la misma adquisición, es decir, exactamente el
registro que el osciloscopio está dibujando. HUSBB usa este comando, así que no hay conmutación de
canales, no se pierden muestras (los 3850 puntos en pantalla de cada canal) y la relación temporal
entre CH1 y CH2 es real. Una vez que los dos canales llegan al PC, todo lo demás se calcula allí.
Detalles: [docs/PROTOCOL.md](docs/PROTOCOL.md) (en inglés).

## Funciones

**Osciloscopio**
- Los dos canales en vivo con los colores del osciloscopio (CH1 amarillo, CH2 verde), unos 1,5
  registros nuevos por segundo: el límite propio del DSO2D15 por USB.
- **Interruptor Live link.** Apagado: HUSBB no envía nada y el DSO2D15 desbloquea sus teclas unos
  5 s después. Encendido: HUSBB vuelve a tomar el control.
- Todo lo que el osciloscopio ofrece por USB, releído tras cada cambio: run / stop, single, auto
  setup; canal encendido/apagado, V/div, posición, **acoplamiento (DC/AC/GND), sonda (1x-1000x),
  límite de 20 MHz, inversión**; time/div, **posición horizontal, YT / XY / roll**; el **modo de
  adquisición propio (normal, promedio, detección de picos, alta resolución) y la profundidad de
  memoria**.
- **Ocho tipos de disparo:** flanco, ancho de pulso, pendiente, timeout, ventana, intervalo, runt y
  vídeo, con holdoff, rechazo de ruido y forzado; un botón de nivel al 50 % calculado de la señal.
- **En la pantalla, como en el osciloscopio:** arrastre la marca de un canal para mover su
  traza, la marca **T** para el nivel de disparo y el **▼** para la posición del disparo - la
  traza sigue al puntero y el ajuste va al osciloscopio al soltar; un doble clic los centra. Un
  **menú con clic derecho** añade una medida de la traza bajo el puntero y activa cursores,
  retención, copia y exportación.
- **La pantalla del propio osciloscopio** como imagen (`:DISPlay:DATA?`).

**Generador (la "D" de DSO2D15)**
- Salida encendida/apagada; seno, cuadrada, rampa, exponencial, ruido, DC y las cuatro memorias
  arbitrarias; frecuencia, amplitud, offset y ciclo de trabajo; **modulación AM / FM** y **burst**.
- **Editor de ondas:** formas (sinc, gaussiana, seno amortiguado, cardíaca, escalera, ...), una
  **fórmula** (`sin(2*pi*3*x) * exp(-2*x)`), **dibujo a mano alzada**, importación desde CSV / TXT /
  WAV / `.arb` o desde una traza capturada, exportación a `.arb` (el formato del osciloscopio) o CSV,
  y **carga en ARB1-ARB4** - el mismo protocolo que el WaveEditor de Hantek, obtenido de él y del
  firmware.

**Análisis en el PC**
- **Espectro (FFT)** de CH1, CH2 y el canal matemático: ventanas rectangular, Hann, Hamming,
  Blackman-Harris y flat-top, escala en dBV, eje de frecuencia lineal o logarítmico, promedio o
  retención de picos, lista de picos, **THD, THD+N, SFDR, SNR, SINAD y ENOB**, niveles de armónicos
  en dBc y un **espectrograma**. Se abre con **los diez primeros armónicos de la señal**, los nombra
  en la lista de picos y los sigue; con doble clic se ve todo el rango.
- **Armónicos en barras, como en un analizador de energía**: cuánto hay de cada múltiplo de la
  fundamental, hasta el 10.º, 25.º o 50.º, en porcentaje, valor eficaz o dB, con CH1, CH2 y el canal
  matemático lado a lado y el **THD**. Se calculan sobre periodos completos: una onda cuadrada tiene
  su 33,3 %, 20,0 % y 14,3 % con cualquier base de tiempo. Un clic en un armónico dibuja sobre la
  traza la suma de todos hasta él.
- **Respuesta en frecuencia (diagrama de Bode)** con el generador integrado: barrido senoidal
  logarítmico con base de tiempo y V/div ajustados en cada frecuencia, ganancia y fase de los dos
  canales, **ancho de banda a -3 dB, márgenes de fase y de ganancia** en el gráfico, exportación
  PNG, SVG, PDF o CSV.
- **Prueba de máscara (pasa/falla):** una banda alrededor de una traza; cada registro nuevo se
  comprueba, las muestras fuera de la banda se marcan, contadores, parada y retención al fallar,
  máscaras guardadas y cargadas como CSV.
- **Límites en las medidas:** un límite inferior y uno superior para cualquier medida de la tabla;
  los valores se ven en verde o rojo, los fallos se cuentan por medida y por registro, y un registro
  que falla puede pitar (Windows), detener el osciloscopio y retener el registro, guardarse como CSV
  y PNG y anotarse en un registro de fallos, para pruebas largas sin vigilancia. El informe PDF
  muestra PASS / FAIL.
- **Canal matemático:** CH1 + CH2, CH1 - CH2, CH2 - CH1, CH1 × CH2, CH1 / CH2, inversión, valor
  absoluto, derivada, integral, filtro paso bajo sin desfase, componente AC - y una **fórmula** de
  CH1, CH2 y el tiempo con su propia unidad (`ch1 * ch2` en W, `ch2 / 0.1` en A para un shunt,
  `20 * log10(abs(ch2 / ch1))` en dB; funciones trigonométricas, exponenciales, de redondeo y
  mín/máx).
- **Decodificación serie: UART** (con detección de baudios), **I2C**, **SPI**, **CAN** (tramas
  estándar y extendidas, bits de relleno, CRC y ACK comprobados, detección de la velocidad) y
  **LIN** (velocidad medida en el byte de sincronía, paridad del identificador, checksum clásico y
  mejorado) y **1-Wire** (reset y presencia, órdenes y códigos ROM con su CRC, búsquedas, overdrive;
  el scratchpad de un termómetro DS18B20 se lee en °C), bajo la traza y en una lista que se guarda
  como CSV. Al pasar el puntero por un elemento de la lista se marca en la pantalla; un clic retiene
  el registro y amplía la vista sobre él.
- **Modo XY** con la fase CH1 → CH2; **promedio** (2-256 registros) y **envolvente**,
  **persistencia**, **histograma de tensión**, **sin(x)/x**, dos **formas de onda de referencia**.
- **Zoom y desplazamiento** con la rueda y el ratón; una **franja con todo el registro** en la parte
  superior muestra qué parte se ve, y su marco se arrastra para recorrerlo.

**Mediciones**
- 40 por traza - frecuencia, periodo, ±ciclo de trabajo, ±ancho, tiempos de subida y bajada, pico a
  pico, máximo, mínimo, alto, base, medio, amplitud, media, RMS, RMS AC, media y RMS de un ciclo,
  sobreimpulso, preimpulso, RMS en dBV / dBu, potencia en dBm a 50 Ω - y además **retardo y fase**
  CH1 → CH2.
- Nuevas: **±velocidad de subida (slew rate)**, nivel superior (90 %) e inferior (10 %), **área y
  área de ciclo**, **factor de cresta**, **THD**, **instante del máximo y del mínimo**, **ancho de ráfaga**,
  **número de ±pulsos y flancos**.
- Una tabla con **estadísticas** (valor, media, mín, máx, σ, cuenta) y una minigráfica por fila; un
  gráfico de **tendencia** de cualquier medición; **cursores de tiempo y tensión** sobre muestras
  reales; marcadores. **Copie la tabla** (o una fila) a una hoja de cálculo, con formato o como
  números simples con unidad; clic derecho en una fila para su tendencia, sus límites o quitarla.
  Arrastre las filas para ordenarlas; Supr quita la seleccionada. Cada medición tiene una
  definición de una línea: apunte a su nombre en la pestaña Measure.
- **Medir una parte del registro**: todo el registro, lo que muestra la pantalla (zoom) o el
  tramo entre los cursores de tiempo, con el resto de la pantalla atenuado. Las **estadísticas por
  ciclo** cuentan cada ciclo del registro en periodo, frecuencia, anchos, ciclo de trabajo, subida y
  bajada, de modo que mín, máx y σ muestran el jitter de un ciclo a otro. El botón sobre la tabla
  cambia ambas cosas.
- **Ver de dónde sale un valor**: al pasar el puntero sobre una medida de la tabla - o del menú
  de la pantalla, antes de añadirla - la pantalla marca los niveles, flancos y tramos en los que se
  toma (los niveles del 10 % y 90 % y el flanco de un tiempo de subida, un periodo, el retardo entre
  canales) con una línea sobre cómo se mide. Un clic en la fila deja las marcas; Esc las quita.
- **Nombres para las trazas** (Vin, Vout, ...) junto a sus marcadores en la pantalla, en la tabla,
  las gráficas y el informe; los archivos y las órdenes conservan CH1, CH2 y MATH.

**Gráficas** - un espacio de trabajo para examinar los registros en el PC
- Una, dos o cuatro gráficas a la vez: **forma de onda, espectro, XY, histograma, tendencia y
  distribución** de una medición, cada una con sus propias fuentes y ajustes.
- **Herramientas:** zoom con la rueda (x; Mayús: y; Ctrl: ambos), **zoom de recuadro**, desplazar,
  deshacer zoom, ajustar; ejes lineales o **logarítmicos**; ejes de tiempo o frecuencia
  **enlazados** entre gráficas.
- **Marcadores A y B** con una tabla en vivo entre ellos: valor en A y B, B - A, mín, máx, media,
  RMS, pico a pico, σ, Δt y 1/Δt; **notas** fijadas a la gráfica; lectura del puntero en cada traza.
- **Instantáneas:** conservar las trazas en pantalla y comparar con ellas los registros
  posteriores (en discontinuo), o importar un CSV como traza.
- **Exportar** la gráfica seleccionada o todas en una figura: **PNG** (hasta 4K), **SVG**
  (vectorial), **PDF** o **CSV**, oscuro o claro (para imprimir), con título, fecha y tabla de
  estadísticas - como en pantalla, con marcadores, notas y zoom. **Copiar como imagen** al
  portapapeles.

**Figuras para informes** - la vista Figure convierte un registro en un gráfico para un informe
- **Send to figure** (menú de la pantalla, menú Export) toma lo que muestra la pantalla: trazas,
  referencias, zoom, cursores, marcadores, las mediciones con su media, mínimo y máximo hasta ese
  momento y los ajustes del osciloscopio. El espectro, una **curva de Lissajous (XY)**, un diagrama
  de Bode y cualquier gráfica de la vista Graphs también se envían. Además abre archivos CSV y TXT
  (exportaciones, grabaciones, registros de mediciones, datos de otros programas) y figuras
  guardadas (`.husbbfig`).
- **Anotaciones**: texto, flechas, líneas, rectángulos, elipses y tramos resaltados, que siguen a la
  forma de onda al hacer zoom; **cursores de tiempo y de nivel** con lectura; **puntos de
  seguimiento** que siguen una traza y muestran su valor.
- Colores del tema por defecto, y se puede cambiar cada color, grosor, tipo de línea (continua,
  discontinua, de puntos, de trazo y punto) y **punto de medida** (círculo, cuadrado, triángulo...);
  voltios por división y posición por traza; curvas tal como se muestrearon, **sin(x)/x** o
  **suavizadas**. Exporta **PNG (1x, 2x, 4x), SVG o PDF**, o copia la imagen.
- **Ajuste de curvas**: una constante de tiempo, un seno, una oscilación amortiguada (frecuencia, ζ,
  Q), una frecuencia de corte, un filtro de segundo orden, una pendiente o una resistencia, cada valor
  con su error estándar y la curva con su R²; o la **teoría** sobre la medición, también con una
  fórmula propia (`R = 1.6k; C = 100n; 3.3*(1 - exp(-t/(R*C)))`). En los armónicos, un trazo marca
  dónde debe acabar cada barra.
- **Datos nuevos en una figura terminada** (U): el título, las notas, los cursores, los nombres, los
  colores y el tamaño se quedan; las mediciones y las curvas ajustadas siguen al nuevo registro.
- **Compuestas como en un artículo**: la unidad una sola vez en el título del eje, *Time (ms)*, o en
  cada número como en el osciloscopio; **subíndices y superíndices** (V_out, 10^-6) y una paleta de
  símbolos (Ω, µ, τ, φ, ±...).
- **Blanco y negro con un clic** (B): tinta negra sobre papel blanco, cada traza se distingue por su
  línea y sus puntos, para revistas, tesis e impresoras sin color - el PNG en escala de grises, el
  PDF sin color.
- **Para imprimir**: páginas en **centímetros** (ancho de página, mediana, columna de un artículo o
  cualquier ancho) con las etiquetas en **puntos**; los archivos PNG, SVG y PDF llevan ese ancho.
  PDF **vectorial**, letra **con serifa** con los anchos de Times New Roman y simulaciones de
  **LTspice** sobre la medición.
- **Toda imagen exportada va firmada**: una banda de título arriba (*HUSBB HantekUSBBridge*) y una
  banda de firma abajo (*bugra* a la izquierda, *github.com/bugragungoz* a la derecha), con el
  estilo del tema; ambas se desactivan en Ajustes.

![Vista Figure: un registro enviado a una figura con una nota, una flecha, cursores y puntos de seguimiento, listo para exportar (modo demo)](docs/screenshot-figure.png)

**Grabación y exportación**
- **CSV como lo quiere la hoja de cálculo**, para cada CSV que escribe HUSBB: coma, punto y coma o
  tabulador, punto o coma decimal (Excel en español), números científicos o simples, tiempo en s,
  ms o µs y los ajustes del osciloscopio en líneas `#`. Las grabaciones y los registros de
  mediciones pueden detenerse solos tras un número de registros o un tiempo; un registro de
  mediciones se abre como figura de los valores en el tiempo.
- **Historial** de los últimos 100-5000 registros: congela la pantalla y retrocede con las flechas.
- **Grabar cada registro** en CSV, o un **registro de mediciones** para pruebas largas.
- **Exportar** con un clic (PNG, CSV, WAV, CSV del espectro), y Guardar como **TXT (Excel), JSON,
  NumPy**, un **informe PDF** de una página o **copiar la pantalla** (también invertida, para
  imprimir).
- **Archivos de configuración:** los ajustes de análisis y los canales, base de tiempo, disparo,
  adquisición y generador del osciloscopio en un archivo de texto (una configuración cargada nunca
  enciende la salida del generador).
- **Sesiones:** guarde todo el historial - cada registro con sus ajustes - en un solo archivo
  `.husbb` comprimido y ábralo más tarde, en cualquier PC y sin el osciloscopio, para recorrerlo,
  medir, decodificar y exportar; las estadísticas de medida y la tendencia abarcan entonces toda la
  sesión. Arrastre un archivo `.husbb` o `.ron` a la ventana para abrirlo; **Abrir reciente** (menú
  Exportar, Ctrl+K) lista las últimas sesiones y configuraciones.
- **Control remoto** (apagado hasta que se enciende en Ajustes): scripts en el mismo ordenador -
  Python, MATLAB, LabVIEW - envían comandos de estilo SCPI por TCP para leer medidas y formas de
  onda, cambiar los ajustes del osciloscopio y del generador y guardar archivos mientras HUSBB
  muestra el osciloscopio. Solo pueden conectarse programas locales; vea
  [docs/REMOTE.md](docs/REMOTE.md) y [examples/remote.py](examples/remote.py).

**Seguro por diseño** - HUSBB solo envía comandos de una lista fija; los comandos de fábrica, EEPROM
y calibración del firmware se rechazan en el código. El **modo demo** simula un DSO2D15, generador
incluido.

**Siete temas**, se cambian en Ajustes: **Bugra** (predeterminado) - negro cálido, un solo acento verde,
controles redondeados; **Bugra light** - papel cálido con pantalla blanca, ideal para imprimir;
**Lab** - paneles pizarra sobre azul profundo con tarjetas de canal; **Hantek** - la pantalla del
propio DSO2D15, color por color, con su retícula, recuadros y etiquetas; **Graphite** - grises
neutros y azul; **Midnight** - azul marino profundo y turquesa; **Paper** - blanco frío para
imprimir. Las figuras y las imágenes exportadas siguen el tema o uno propio.

**Rápido de usar** - **Ctrl+K** encuentra cualquier orden con unas pocas letras ("meas rise ch2",
"export", "xy") y la ejecuta con Intro; el **tamaño de la interfaz** va de 90 a 150 % en Ajustes o
con Ctrl + y Ctrl -, y en pantallas pequeñas de portátil las barras de herramientas se reducen a
iconos. Hasta que el osciloscopio está conectado, la pantalla muestra hasta dónde llegó la conexión
- controlador VISA, USB, sesión - y qué probar en cada paso; en el primer arranque una tarjeta breve
muestra lo que el ratón puede hacer en la pantalla. **Ctrl+Z** deshace un ajuste arrastrado en la
pantalla, un ajuste automático y una medida o marca quitada; la confirmación al pie de la pantalla
también tiene un botón **Undo** (deshacer).

![De dónde sale un valor: tiempo de subida de CH1 seleccionado en la tabla, sus niveles del 10 % y 90 % y el flanco medido marcados en la pantalla (modo demo)](docs/screenshot-marks.png)

![Gráficas: forma de onda con marcadores A y B y una nota, espectro, histograma y tendencia de frecuencia, cada una con una instantánea y sus estadísticas (modo demo)](docs/screenshot-graphs.png)

![Tiempo y espectro: picos, THD, ajustes de matemáticas y FFT (modo demo)](docs/screenshot-fft.png)

![Armónicos en barras: una onda cuadrada (CH2) y lo que deja de ella un filtro RC paso bajo (CH1), con la suma de los cinco primeros armónicos encima (modo demo)](docs/screenshot-harmonics.png)

![Envolvente, persistencia, histograma y la tendencia de una medición (modo demo)](docs/screenshot-analysis.png)

![Generador: una onda arbitraria cargada en ARB2, mostrada en CH1, con su espectro y espectrograma (modo demo)](docs/screenshot-generator.png)

![Respuesta en frecuencia de un paso bajo resonante: ganancia y fase, ancho de banda a -3 dB y margen de fase, barrida con el generador integrado (modo demo)](docs/screenshot-bode.png)

## Descarga

En [Releases](https://github.com/bugragungoz/HUSBB/releases/latest):
- **`HUSBB-<versión>-x64.msi`** - instalador: HUSBB se instala en *Program Files*, con acceso
  directo en el menú Inicio y en el escritorio; se desinstala en *Configuración -> Aplicaciones*.
  Los ajustes se conservan al actualizar.
- **`HUSBB-<versión>.exe`** - el mismo programa como un solo archivo portátil, sin instalación.

Qué cambió en cada versión: [CHANGELOG.md](CHANGELOG.md) (en inglés).

Lo único que necesita Windows para hablar con el osciloscopio es un VISA, igual que el software de
Hantek; el CD de Hantek incluye incluso el instalador de Keysight IO Libraries
(`Driver/IOLibSuite_*.exe`). Si falta, HUSBB muestra un enlace. HUSBB no está firmado, así que
Windows SmartScreen puede preguntar una vez: *Más información* -> *Ejecutar de todas formas*.

## Requisitos

- Windows 10 u 11 de 64 bits y un Hantek DSO2D15 (probado con el firmware 3.0.1(250418.00)).
- Un VISA compatible con USBTMC, para que el osciloscopio aparezca en el Administrador de
  dispositivos en *USB Test and Measurement Devices*: Keysight IO Libraries o R&S VISA (probado con
  R&S VISA 7.2 y el controlador IVI `ausbtmc`). HUSBB carga `visa64.dll` en tiempo de ejecución.
- El puerto USB-B **trasero** del osciloscopio.
- Gráficos con Direct3D 12, o Vulkan si falla (no se usa OpenGL: algunos controladores OpenGL
  de AMD fallan al arrancar). `WGPU_BACKEND=vulkan` fuerza Vulkan.

### Si el DSO2D15 se desconecta una y otra vez

En un portátil con todos los puertos USB 3.x, el DSO2D15 desaparecía del bus al cabo de entre 30 s y
5 min, sin ningún tráfico e incluso funcionando con batería (Windows registra el evento Kernel-PnP
1010, *"surprise removed as it is reported as missing on the bus"*). **Un simple hub USB 2.0 entre
el portátil y el osciloscopio lo solucionó.** `tools/idle_watch.ps1` reproduce la prueba.

## Teclas y ratón

| | |
|---|---|
| Espacio / S | run-stop / single (en el osciloscopio) |
| H, ← / → | congelar, recorrer el historial |
| E | exportar (Gráficas: la gráfica seleccionada como PNG) |
| F11 | pantalla completa |
| F | siguiente vista (tiempo, tiempo + FFT, FFT, XY, gráficas, Bode) |
| Esc | volver al directo, deseleccionar la medida, restablecer el zoom |
| Supr | quitar la medida seleccionada |
| F1 | todas las teclas y acciones del ratón |
| Ctrl+K | buscar y ejecutar una orden |
| Ctrl+Z | deshacer el último cambio: ajuste arrastrado, ajuste automático, medida quitada o movida, marca quitada |
| Ctrl + / Ctrl - / Ctrl 0 | interfaz más grande / más pequeña / 100 % |
| Arrastrar 1, 2, M, T, ▼ | mover una traza, el nivel de disparo, el punto de disparo |
| Rueda, arrastrar | zoom y desplazamiento del tiempo (espectro: frecuencia; Mayús+rueda: escala dB) |
| Doble clic / clic derecho | añadir / quitar un marcador o abrir el menú de la pantalla |
| Gráficas: V Z M N | inspeccionar, zoom de recuadro, marcadores A/B, nota |
| Gráficas: A, Retroceso, Supr, C | ajustar todo, deshacer zoom, borrar marcadores y notas, instantánea |
| Gráficas: rueda, Mayús / Ctrl + rueda | zoom en x, y, ambos; clic derecho para el menú de la gráfica |

## Compilar y ejecutar

Con [Rust](https://rustup.rs) (stable, toolchain MSVC):

```bash
cargo build --release
```

Instalador y exe portátil en `dist\` (necesita WiX Toolset 5; los dos comandos de preparación están al principio del script):

```powershell
tools\build_msi.ps1
```

```bash
target\release\HUSBB.exe
```

Opciones de línea de comandos, sobre todo para automatización:

```
--demo                       osciloscopio simulado, no se envía nada por USB
--resource <nombre VISA>     usar este osciloscopio en lugar del primero encontrado
--view time|split|fft|xy|graphs|bode|figure|editor
                             empezar en esta vista
--dock scope|analysis|measure|generator|record
                             empezar con esta pestaña del panel lateral
--bottom measurements|trend|decode
                             empezar con esta pestaña bajo la pantalla
--cursors track|voltage      empezar con los cursores visibles
--screenshot <archivo.png>   guardar la ventana tras --after segundos (8 por defecto) y salir
--set theme=bugra|bugra-light|lab|hantek|graphite|midnight|paper
                             empezar con este tema
--set harmonics=on           las vistas FFT muestran los armónicos en barras
--set setup=<archivo.ron>    abrir un archivo de configuración (la parte del osciloscopio se envía al conectar)
--set session=<archivo.husbb> abrir una sesión guardada
--set limit=<fila>:<mín>:<máx>
                             límites de una fila de la tabla de medidas (1 = primera; un límite puede quedar vacío)
--set remote=on|<puerto>     permitir que los scripts de este ordenador controlen HUSBB por TCP (docs/REMOTE.md)
--set mathf=<fórmula>        canal matemático a partir de una fórmula, p. ej. "ch1 * ch2"
--set mathunit=<unidad>      su unidad: V, A, W, Ω, V², V/V, dB, °, %
<archivo>                    abrir una sesión (.husbb) o una configuración (.ron), como «Abrir con»
--set bode=run               iniciar un barrido de respuesta en frecuencia
--set link=off               empezar con el enlace en vivo apagado (no se envía nada)
--set name1=<nombre>         un nombre para CH1 (name2, namem: CH2, MATH)
--set gate=record|screen|cursors
                             sobre qué se mide; --set cursors=<t1>,<t2> y --set zoom=<t1>,<t2>
                             colocan los cursores de tiempo y el zoom (segundos)
--set cycles=on              estadísticas por ciclo
--set open=help|settings|commands
                             abrir un diálogo; --set commands=<palabras> rellena la búsqueda
--help, --version            esta lista de opciones, la versión
```

`HUSBB_VISA=<ruta>` elige la biblioteca VISA de forma explícita (en Linux y macOS HUSBB también
busca NI, R&S y Keysight VISA en sus ubicaciones habituales). `HUSBB_PERF=1` escribe cada 5 segundos
en el registro (`husbb.log`) los fotogramas por segundo y el tiempo por fotograma.

Pruebas de hardware (con el DSO2D15 conectado):

```bash
cargo run --example probe
```

```bash
cargo run --example link
```

Pruebas unitarias (procesamiento de señal y paquetes grabados de un DSO2D15 real en `tests/data`):

```bash
cargo test
```

## Estructura

| | |
|---|---|
| `src/visa.rs` | enlace con VISA, cargado en tiempo de ejecución |
| `src/protocol.rs` | analizador del flujo `:WAVeform:DATA:DISP?` |
| `src/scope.rs` | comandos y ajustes del DSO2D15 |
| `src/acquire.rs` | hilo de adquisición, live link, reconexión, fuente demo |
| `src/demo.rs` | el DSO2D15 simulado |
| `src/props.rs` | ajustes del osciloscopio y del generador, la lista de comandos |
| `src/awg.rs` | ondas arbitrarias: formas, fórmula, archivos, formato de carga |
| `src/expr.rs` | fórmulas: análisis y evaluación, para el canal matemático y el generador |
| `src/decode.rs` | decodificadores UART, I2C, SPI, CAN, LIN y 1-Wire |
| `src/bode.rs` | barrido de respuesta en frecuencia, ganancia y fase, ancho de banda y márgenes |
| `src/mask.rs` | máscara pasa/falla: banda, prueba, CSV |
| `src/limits.rs` | límites en las medidas: cotas, veredictos, registro de fallos |
| `src/setup.rs` | el estado del osciloscopio como configuración y los comandos que lo restauran |
| `src/session.rs` | archivos de sesión: los registros del historial con sus ajustes, comprimidos |
| `src/remote.rs` | control remoto: comandos SCPI, el servidor TCP local |
| `src/formats.rs` | salida TXT, JSON, NumPy y PDF |
| `src/measure.rs` | mediciones, retardo y fase, formato de números |
| `src/spectrum.rs` | FFT, ventanas, picos, THD / SNR / SINAD / ENOB |
| `src/dsp.rs` | canal matemático, filtro paso bajo, sin(x)/x, estadísticas |
| `src/record.rs` | grabación, registro de mediciones, WAV, archivos de referencia |
| `src/chart.rs` | modelo de gráfica, ejes y marcas, estadísticas, exportación SVG / PNG / CSV |
| `src/ui/` | ventana, pantallas (tiempo, FFT, XY), paneles, tabla de mediciones, tendencia |
| `src/ui/graph.rs`, `plot.rs` | el espacio de gráficas y su gráfica interactiva |
| `src/ui/bode.rs`, `mask_test.rs`, `limit_test.rs`, `setup_file.rs`, `session_file.rs`, `remote_ctl.rs` | vista de Bode, prueba de máscara, límites, archivos de configuración y de sesión, comandos remotos |
| `src/ui/theme.rs`, `icons.rs`, `widgets.rs` | los temas, el conjunto de iconos y los controles |
| `installer/`, `tools/build_msi.ps1` | paquete de Windows Installer (WiX) |
| `docs/PROTOCOL.md` | lo que encontró el análisis del firmware |
| `docs/MANUAL.md`, `docs/MANUAL.tr.md` | el manual de usuario, en inglés y turco |
| `docs/REMOTE.md`, `examples/remote.py` | los comandos de control remoto y un cliente en Python |

## Cómo se hizo

HUSBB se construyó con **Claude Opus 5.5 y 5.6**. El protocolo del DSO2D15 se obtuvo mediante ingeniería
inversa de la actualización de firmware original del osciloscopio y del software de PC de Hantek,
solo con análisis estático de los archivos; no se escribió ni se flasheó nada en el osciloscopio.
HUSBB solo envía lo que también se puede hacer desde el panel frontal.

## Créditos

Trabajo previo sobre el protocolo: [phmarek/hantek-dso2000](https://github.com/phmarek/hantek-dso2000)
y el [hilo de EEVblog sobre la serie DSO2000](https://www.eevblog.com/forum/testgear/hantek-dso2x1x-models-master-thread/).
Las ideas de funciones vienen de otros proyectos abiertos de Hantek (no se tomó código de ellos):
[OpenHantek6022](https://github.com/OpenHantek/OpenHantek6022),
[OpenHantek](https://github.com/OpenHantek/openhantek),
[adapt-to-it/hantek-oscilloscope](https://github.com/adapt-to-it/hantek-oscilloscope),
[hantek1008py](https://github.com/mfg92/hantek1008py) y
[hantek-dso2000-quick-fetch](https://github.com/phmarek/hantek-dso2000-quick-fetch).
Fuentes: [Geist](https://github.com/vercel/geist-font),
[JetBrains Mono](https://github.com/JetBrains/JetBrainsMono) y
[Liberation Serif](https://github.com/liberationfonts/liberation-fonts), todas bajo la SIL Open Font
License 1.1 (`assets/fonts/OFL-*.txt`). Sin relación con Hantek; este repositorio no incluye software ni firmware
de Hantek.

## Licencia

[MIT](LICENSE)
