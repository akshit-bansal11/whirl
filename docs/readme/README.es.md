<!-- source: sha256:c6927e65d5cf -->
<h1 align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="../../assets/brand/whirl/whirl-wordmark-dark.svg"><img src="../../assets/brand/whirl/whirl-wordmark-light.svg" width="300" alt="Whirl"></picture></h1>

<p align="center">Un menú circular para Windows que se abre en el puntero del ratón: abre aplicaciones, ejecuta comandos, actúa sobre texto seleccionado y convierte archivos.</p>

<p align="center">
<a href="https://github.com/akshit-bansal11/whirl/actions/workflows/ci.yml"><img src="https://github.com/akshit-bansal11/whirl/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
<a href="https://github.com/akshit-bansal11/whirl/releases/latest"><img src="https://img.shields.io/github/v/release/akshit-bansal11/whirl" alt="Última versión"></a>
<a href="https://github.com/akshit-bansal11/whirl/releases"><img src="https://img.shields.io/github/downloads/akshit-bansal11/whirl/total" alt="Descargas totales"></a>
<a href="../../LICENSE"><img src="https://img.shields.io/github/license/akshit-bansal11/whirl" alt="Licencia"></a>
<img src="https://img.shields.io/badge/platform-Windows%2010%20and%2011-informational" alt="Plataforma: Windows 10 y 11">
<a href="https://akshit-bansal11.github.io/whirl/"><img src="https://img.shields.io/badge/website-akshit--bansal11.github.io%2Fwhirl-black" alt="Sitio web"></a>
</p>

<!-- languages:start -->
<p align="center"><a href="../../README.md">English</a> · <a href="README.ar.md">العربية</a> · <a href="README.de.md">Deutsch</a> · <a href="README.es.md">Español</a> · <a href="README.fr.md">Français</a> · <a href="README.hi.md">हिन्दी</a> · <a href="README.it.md">Italiano</a> · <a href="README.ja.md">日本語</a> · <a href="README.ko.md">한국어</a> · <a href="README.nl.md">Nederlands</a> · <a href="README.pl.md">Polski</a> · <a href="README.pt-BR.md">Português (Brasil)</a> · <a href="README.ru.md">Русский</a> · <a href="README.tr.md">Türkçe</a> · <a href="README.zh-CN.md">简体中文</a></p>
<p align="center">Traducido con ayuda de IA. El <a href="../../README.md">README en inglés</a> es el más reciente.</p>
<!-- languages:end -->

<p align="center"><img src="../../assets/wheel-full.png" width="520" alt="La rueda de Whirl: de 1 a 10 elementos que llenan el círculo, para aplicaciones, carpetas, comandos y más."></p>

## Por qué Whirl

Las cosas que usas a menudo están a una tecla y un movimiento de distancia, esté donde esté el puntero. Mantén pulsado **Alt+Q**, apunta y suelta. Los archivos que estés arrastrando se pueden cambiar a otro formato en la misma rueda, en tu propio PC.

## Funciones

- Abre aplicaciones, archivos, carpetas y sitios web, ejecuta comandos y pulsa atajos de teclado.
- Submenús: un elemento puede contener hasta 10 más, y cada uno de ellos hasta 5 en un tercer nivel.
- Una rueda distinta para el texto seleccionado y una para cada aplicación que elijas.
- Un conversor integrado: arrastra archivos sobre un formato.
- Tus propios iconos. Las aplicaciones muestran su propio icono y los sitios web muestran el suyo.
- Una ventana de ajustes donde la propia rueda es el editor.

<details>
<summary><b>Más sobre las funciones</b></summary>

- Úsalo con el ratón o con el teclado. Escribe para buscar.
- Hasta 8 ruedas de uso diario, que cambias con Page Up y Page Down, y hasta 32 ruedas para aplicaciones concretas. Se incluye una rueda para VS Code.
- Las acciones difíciles de deshacer, como reiniciar, solo se ejecutan mientras las mantienes pulsadas.
- Sigue los temas de contraste de Windows.
- Tiene 143 iconos más para elegir además del conjunto inicial.
- Tus propios iconos pueden venir de un archivo SVG, de código SVG pegado o de una imagen.
- Escrito en Rust. Dibuja con el propio Windows, así que no lleva ningún motor web dentro.

</details>

Medido en las máquinas Windows de GitHub en el commit `02d6440`: instalador de 8.3 MB (8,330,304 bytes), instalado 29.8 MB (29,846,424 bytes), 5.2 MB de memoria privada en reposo, la rueda se abre en 22.8 ms (mediana) y 24.2 ms (95 % de las aperturas). En tu PC variará.

## Instalación

Whirl necesita Windows 10, versión 1607 o posterior, o Windows 11, de 64 bits.

1. Descarga `Whirl-<version>-x64-setup.exe` desde la [página de versiones](https://github.com/akshit-bansal11/whirl/releases/latest).
2. Ejecútalo. El instalador no tiene firma de código, así que Windows puede mostrar **Windows protegió su PC**. Esto significa que Windows no conoce al editor. Si confías en el archivo, elige **Más información** y luego **Ejecutar de todas formas**.

Se instala solo para tu usuario y no pide permisos de administrador. Después, Whirl queda en la bandeja del sistema, junto al reloj. Haz clic en su icono para abrir la rueda o clic derecho para ver el menú. Si hay una versión anterior de Whirl ejecutándose, ciérrala desde ese menú antes de instalar.

Para comprobar el archivo antes, compara su huella con la línea en `SHA256SUMS` de la misma versión:

```powershell
Get-FileHash .\Whirl-<version>-x64-setup.exe -Algorithm SHA256
```

Con la [CLI de GitHub](https://cli.github.com) también puedes comprobar que el archivo se compiló en este repositorio:

```powershell
gh attestation verify .\Whirl-<version>-x64-setup.exe --repo akshit-bansal11/whirl
```

## Inicio rápido

1. Mantén pulsado **Alt+Q**. La rueda se abre en el puntero.
2. Apunta a un espacio o pulsa las teclas de flecha.
3. Suelta para elegirlo. También sirve un clic o **Enter**. Los espacios con submenú abren un segundo anillo.
4. Suelta en el centro, o pulsa **Escape**, para cerrar la rueda.
5. Selecciona algo de texto y vuelve a mantener pulsado **Alt+Q**. Tendrás una rueda para ese texto.

Ese es el modo **Quick**. En el modo **Manual**, que se elige en **How to pick** en Ajustes, pulsas **Alt+Q** una vez y luego haces clic.

Todas las teclas están en la [guía del usuario](../USER-GUIDE.md#keys).

## Arrastrar para convertir

1. Empieza a arrastrar uno o más archivos en el Explorador de archivos. Mantén pulsado el botón del ratón.
2. Pulsa **Alt+Q**. La rueda muestra en qué se pueden convertir esos archivos.
3. La rueda toma los archivos al momento: suelta el botón del ratón y elige un formato.

Los archivos nuevos se guardan junto a los originales. Los originales no se modifican y no se sobrescribe nada. Funciona con imágenes, PDF, vídeo, audio, subtítulos, documentos, hojas de cálculo, datos, archivos comprimidos, libros electrónicos, fuentes, modelos 3D, mapas, contactos y dibujos. La [lista completa de formatos](../USER-GUIDE.md#what-it-converts) y los límites están en la guía del usuario.

## Escalar imágenes

Haz una imagen 2, 4, 8 o 16 veces más ancha y alta con un modelo de IA que se ejecuta en tu PC. Descarga un modelo en Ajustes, página **Add-ons** (Complementos), y luego elige **Upscale** (Escalar) en la página **Tools** (Herramientas) de la rueda del conversor. Necesita una tarjeta gráfica con Vulkan, y el resultado tiene como máximo 268 megapíxeles.

## Descargar desde un enlace

Arrastra un enlace y pulsa **Alt+Q**: la rueda lo toma. Guarda el vídeo como MP4, WEBM o MKV, en las calidades que tenga el enlace, o solo el sonido como MP3, M4A u Opus, o sus subtítulos. Esto usa yt-dlp, que descargas en Ajustes, página **Add-ons**. Descarga solo aquello a lo que tengas derecho; muchos sitios lo prohíben en sus condiciones.

## Ajustes

Haz clic derecho en el icono de la bandeja y elige **Settings** (Ajustes). Arrastras una casilla, como aplicación, sitio web o submenú, a un espacio de la rueda, arrastras los espacios para moverlos y sueltas uno en **Bin** (Papelera) para quitarlo. También puedes soltar archivos, programas y enlaces web sobre un espacio. Además, puedes cambiar el atajo de teclado, activar **Start with Windows** (Iniciar con Windows) y elegir cómo se guardan los archivos convertidos. Los cambios se guardan solos y **Undo** (Deshacer) revierte los cambios en tus ruedas uno por uno.

La primera vez que se ejecuta Whirl, las aplicaciones de la rueda que tienen el icono estándar o un círculo liso reciben su propio icono. Un icono que tú elegiste nunca se reemplaza.

## Documentación

- [Guía del usuario](../USER-GUIDE.md): todo lo que puedes hacer.
- [Arquitectura](../ARCHITECTURE.md): cómo está construido Whirl.
- [Desarrollo](../DEVELOPING.md): compilar, probar y publicar versiones.
- [Registro de cambios](../../CHANGELOG.md): qué incluye cada versión.

## Seguridad y privacidad

- Sin cuenta y sin seguimiento. Whirl no se actualiza solo; las herramientas de descarga tienen un botón **Update** (Actualizar).
- Tus archivos se convierten y se escalan en tu PC. No se suben a ningún sitio.
- Whirl se conecta a internet por su cuenta solo para una cosa: el icono de un sitio web que pongas en la rueda, pedido a ese mismo sitio web. Puedes desactivarlo.
- Solo se obtiene un complemento cuando pulsas **Download** (Descargar) o **Update**. Solo se consulta un enlace después de que la rueda lo haya tomado.
- **Search** (Buscar) sobre texto seleccionado abre tu navegador en Google con ese texto.
- `config.json` contiene comandos que se ejecutan cuando los eliges. No uses uno de alguien en quien no confíes.

Los detalles y cómo informar de un problema están en [SECURITY.md](../../SECURITY.md).

## Desinstalación

1. Haz clic derecho en el icono de la bandeja y elige **Quit** (Salir).
2. Abre **Configuración** de Windows, luego **Aplicaciones** y después **Aplicaciones instaladas**.
3. Busca **Whirl** y elige **Desinstalar**.

Tus ajustes se conservan. Para eliminarlos también, borra la carpeta `%APPDATA%\Whirl`.

## Cómo contribuir

- Un error o algo que Whirl debería hacer: [abre una incidencia](https://github.com/akshit-bansal11/whirl/issues/new/choose).
- Un problema de seguridad: infórmalo en privado, como indica [SECURITY.md](../../SECURITY.md).
- Código: lee [CONTRIBUTING.md](../../CONTRIBUTING.md). Todo el mundo sigue el [código de conducta](../../CODE_OF_CONDUCT.md).

## Apoyo

Whirl es gratuito. Si te resulta útil y quieres agradecerlo con dinero, hay tres formas:

- **[Ko-fi](https://ko-fi.com/akshit_bansal11)**, desde cualquier lugar.
- **[PayPal](https://paypal.me/AkshitBansal141)**, desde cualquier lugar.
- **UPI**, desde cualquier aplicación de UPI en la India: `artistbansal2004@okaxis`

Una estrella, un informe de error o contárselo a alguien ayuda igual.

## Licencia

[MIT](../../LICENSE).

## Créditos

- Iconos de la biblioteca de iconos del proyecto. Algunos se han redibujado a partir de [Lucide](https://lucide.dev) (ISC), parte de los cuales procede de [Feather](https://github.com/feathericons/feather) (MIT).
- El conversor usa [FFmpeg](https://ffmpeg.org), sin modificar, bajo la GNU Lesser General Public License, versión 2.1 o posterior. Su código fuente es [ffmpeg-9.1.tar.xz](https://ffmpeg.org/releases/ffmpeg-9.1.tar.xz), y cada versión incluye el código fuente en `Whirl-<version>-media-sources.zip`.
- FFmpeg incluye LAME, libopus, libvorbis, libogg, libvpx, libwebp, dav1d, zlib y el entorno de ejecución de mingw-w64, cada uno bajo su propia licencia.
- Los complementos no forman parte del instalador; los descargas en Ajustes. Son yt-dlp (GPL-3.0-or-later), QuickJS-NG (MIT), Real-ESRGAN-ncnn-vulkan (MIT), los modelos Real-ESRGAN (BSD-3-Clause) y 4xHFA2k de Philip Hofmann (CC BY 4.0, convertido a ncnn).
- Todas las demás licencias están en `THIRD-PARTY-NOTICES.txt`, que se instala con Whirl. La opción **Licences** (Licencias) del menú de la bandeja lo abre.
- Whirl está inspirado en Kando y Arc. No está afiliado ni respaldado por ninguno de ellos, ni por Microsoft. Windows es una marca comercial de Microsoft.
