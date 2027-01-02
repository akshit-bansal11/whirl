<!-- source: sha256:c39565116053 -->
<h1 align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="../../assets/brand/whirl/whirl-wordmark-dark.svg"><img src="../../assets/brand/whirl/whirl-wordmark-light.svg" width="300" alt="Whirl"></picture></h1>

<p align="center">Un menú circular para Windows, macOS y Linux que se abre donde está el puntero del ratón: abre aplicaciones, ejecuta comandos, actúa sobre el texto seleccionado y convierte archivos.</p>

<p align="center">
<a href="https://github.com/akshit-bansal11/whirl/actions/workflows/ci.yml"><img src="https://github.com/akshit-bansal11/whirl/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
<a href="https://github.com/akshit-bansal11/whirl/releases/latest"><img src="https://img.shields.io/github/v/release/akshit-bansal11/whirl" alt="Última versión"></a>
<a href="https://github.com/akshit-bansal11/whirl/releases"><img src="https://img.shields.io/github/downloads/akshit-bansal11/whirl/total" alt="Descargas totales"></a>
<a href="../../LICENSE"><img src="https://img.shields.io/github/license/akshit-bansal11/whirl" alt="Licencia"></a>
<img src="https://img.shields.io/badge/platform-Windows%20%7C%20macOS%20%7C%20Linux-informational" alt="Plataformas: Windows, macOS, Linux">
<a href="https://akshit-bansal11.github.io/whirl/"><img src="https://img.shields.io/badge/website-akshit--bansal11.github.io%2Fwhirl-black" alt="Sitio web"></a>
</p>

<!-- languages:start -->
<p align="center"><a href="../../README.md">English</a> · <a href="README.ar.md">العربية</a> · <a href="README.de.md">Deutsch</a> · <a href="README.es.md">Español</a> · <a href="README.fr.md">Français</a> · <a href="README.hi.md">हिन्दी</a> · <a href="README.it.md">Italiano</a> · <a href="README.ja.md">日本語</a> · <a href="README.ko.md">한국어</a> · <a href="README.nl.md">Nederlands</a> · <a href="README.pl.md">Polski</a> · <a href="README.pt-BR.md">Português (Brasil)</a> · <a href="README.ru.md">Русский</a> · <a href="README.tr.md">Türkçe</a> · <a href="README.zh-CN.md">简体中文</a></p>
<p align="center">Traducido con ayuda de IA. El <a href="../../README.md">README en inglés</a> es el más reciente.</p>
<!-- languages:end -->

<p align="center"><img src="../../assets/wheel-full.png" width="520" alt="La rueda de Whirl: de 1 a 10 elementos que llenan el círculo, para aplicaciones, carpetas, comandos y más."></p>

## Por qué Whirl

Lo que usas a menudo queda a una tecla y un movimiento, esté donde esté el puntero. Mantén pulsado **Alt+Q** (**Option+Q** en un Mac), apunta y suelta. Los archivos que estás arrastrando pueden cambiar a otro formato en la misma rueda, en tu propio ordenador.

## Funciones

- Abre aplicaciones, archivos, carpetas y sitios web, ejecuta comandos y pulsa atajos de teclado.
- Una rueda tiene de 1 a 10 elementos, que llenan el círculo. Un elemento puede abrir hasta 10 más, y cada uno de ellos hasta 5 en un tercer nivel.
- Las cifras del 1 al 9 y el 0 eligen las diez posiciones.
- Conversor integrado: arrastra archivos sobre un formato.
- Una rueda distinta para el texto seleccionado y una para cada aplicación que elijas.
- Iconos con tres grosores de línea, tus propios iconos y los de tus sitios web; en Windows y macOS, también los de tus aplicaciones.
- Una ventana de ajustes donde la propia rueda es el editor, y el grupo **Look** (aspecto) para la fuente, los tamaños y el grosor de los iconos.

<details>
<summary><b>Más sobre las funciones</b></summary>

- Se usa con el ratón o el teclado. Escribe para buscar.
- Hasta 8 ruedas de uso diario, que cambias con Page Up y Page Down, y hasta 32 ruedas para aplicaciones concretas. En Windows incluye una rueda para VS Code.
- Las acciones difíciles de deshacer, como Restart (reiniciar), solo se ejecutan mientras las mantienes pulsadas.
- Tus iconos pueden venir de un archivo SVG, de código SVG pegado o de una imagen.
- Escrito en Rust. Dibuja su propia rueda, así que no lleva ningún motor web dentro.

</details>

<p align="center"><img src="../../assets/editor.png" width="720" alt="La ventana de ajustes en Windows: la propia rueda es el editor."></p>

<p align="center"><img src="../../assets/look.png" width="390" alt="El grupo Look en Windows: vista previa de la rueda con fuente, tamaño de fuente, tamaño de rueda, tamaño de icono y grosor."> <img src="../../assets/converter.png" width="390" alt="La rueda del conversor para una imagen JPG, con los formatos posibles."></p>

Medido en las máquinas Windows de GitHub en el commit `4739d12`: instalador de 8.5 MB (8,468,848 bytes), 30.3 MB instalado (30,301,409 bytes), 5.1 MB de memoria privada en reposo y la rueda se abre en 17.6 ms (mediana de 11 aperturas; la primera tras el arranque tardó 85.5 ms). En tu PC será distinto. No hay cifras así para macOS ni Linux.

## Instalación

Las versiones para macOS y Linux solo se han comprobado con pruebas automáticas, no por personas en equipos reales. Los tres sistemas tienen la misma ventana de ajustes, donde la propia rueda es el editor.

### Windows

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

### macOS

Whirl necesita macOS 11 o posterior, con Apple silicon o Intel. Descarga `Whirl-<version>-macos-universal.dmg` de la [página de versiones](https://github.com/akshit-bansal11/whirl/releases/latest) y arrastra **Whirl** a **Aplicaciones**.

Apple no ha notarizado Whirl, así que macOS no lo abre a la primera. Si confías en el archivo:

1. Intenta abrir Whirl y cierra el aviso. No muevas Whirl a la Papelera.
2. Abre **Ajustes del Sistema** y luego **Privacidad y seguridad**.
3. Baja, haz clic en **Abrir igualmente** y después en **Abrir**.

Más en [Instalar Whirl en macOS](../INSTALL-MACOS.md).

### Linux

Hay archivos `.deb`, `.rpm` y `.tar.gz` para x64 y arm64. Whirl funciona en X11 y en Wayland con KDE Plasma, GNOME o sway, donde algunas acciones aún no funcionan. Consulta [Instalar Whirl en Linux](../INSTALL-LINUX.md).

## Inicio rápido

1. Mantén pulsado **Alt+Q**. La rueda se abre en el puntero.
2. Apunta a un elemento, usa las flechas o pulsa su número (del 1 al 9, y 0 para el décimo).
3. Suelta para elegirlo. También sirven un clic o **Enter**. Un elemento con submenú abre un segundo anillo.
4. Suelta en el centro, o pulsa **Escape**, para cerrar la rueda.
5. Selecciona algo de texto y vuelve a mantener pulsado **Alt+Q**. Tendrás una rueda para ese texto.

Ese es el modo **Quick**. En el modo **Manual**, que se elige en **How to pick** en Ajustes, pulsas **Alt+Q** una vez y luego haces clic.

Todas las teclas están en la [guía del usuario](../USER-GUIDE.md#keys).

## Arrastrar para convertir

1. Empieza a arrastrar uno o varios archivos en tu gestor de archivos. Mantén pulsado el botón del ratón.
2. Pulsa **Alt+Q**. La rueda muestra en qué se pueden convertir esos archivos.
3. Suelta el botón del ratón y elige un formato. En un Mac, y en Linux con Wayland, mueve antes un poco el puntero para que la rueda vea los archivos.

Los archivos nuevos se guardan junto a los originales. Los originales no se modifican y no se sobrescribe nada. Funciona con imágenes, PDF, vídeo, audio, subtítulos, documentos, hojas de cálculo, datos, archivos comprimidos, libros electrónicos, fuentes, modelos 3D, mapas, contactos y dibujos. La [lista completa de formatos](../USER-GUIDE.md#what-it-converts) y los límites están en la guía del usuario.

## Escalar imágenes

En Windows, macOS y Linux x64. Haz una imagen 2, 4, 8 o 16 veces más ancha y alta con un modelo de IA que se ejecuta en tu PC. Descarga un modelo en los ajustes, página **Add-ons** (complementos), y elige **Upscale** (ampliar) en la página **Edit** (editar) de la rueda del conversor. Necesita una tarjeta gráfica con Vulkan, y el resultado tiene como máximo 268 megapíxeles.

## Descargar desde un enlace

Arrastra un enlace y pulsa **Alt+Q**: la rueda lo recoge. Guarda el vídeo como MP4, WEBM o MKV, en las calidades que tenga el enlace, o solo el sonido como MP3, M4A u Opus, o sus subtítulos. Usa yt-dlp, que descargas en los ajustes, página **Add-ons**. Descarga solo lo que tengas derecho a descargar; muchos sitios lo prohíben en sus condiciones.

## Ajustes

Abre el menú del icono de la bandeja (el de la barra de menús en un Mac) y elige **Settings** (ajustes). Arrastras una ficha, como App, Website o Submenu (submenú), a la rueda, o pulsas **Add item** (añadir elemento), arrastras los elementos para moverlos y sueltas uno en **Bin** (papelera) para quitarlo. También puedes soltar archivos, programas y enlaces web en la rueda. En **Look**, en la página **General**, ajustas la fuente, el tamaño de fuente, el tamaño de la rueda, el de los iconos y su grosor. También puedes cambiar el atajo, activar **Start with Windows** (iniciar con Windows; en macOS y Linux se llama **Start at login**) y decidir cómo se guardan los archivos convertidos. Los cambios se guardan solos, y **Undo** (deshacer) revierte los cambios de tus ruedas uno a uno.

En Windows, la primera vez que se ejecuta Whirl, las aplicaciones de la rueda que tienen el icono estándar o un círculo liso reciben su propio icono. Un icono que hayas elegido nunca se sustituye.

## Documentación

- [Guía del usuario](../USER-GUIDE.md): todo lo que puedes hacer.
- [Arquitectura](../ARCHITECTURE.md): cómo está construido Whirl.
- [Desarrollo](../DEVELOPING.md): compilar, probar y publicar versiones.
- [Registro de cambios](../../CHANGELOG.md): qué incluye cada versión.

## Seguridad y privacidad

- Sin cuenta y sin seguimiento. Whirl no se actualiza solo; las herramientas de descarga tienen un botón **Update** (Actualizar).
- Tus archivos se convierten en tu ordenador. No se suben a ningún sitio.
- Whirl se conecta por su cuenta para una sola cosa: el icono de un sitio web que hayas puesto en la rueda, pedido a ese sitio. Puedes desactivarlo en los ajustes.
- Solo se obtiene un complemento cuando pulsas **Download** (Descargar) o **Update**. Solo se consulta un enlace después de que la rueda lo haya tomado.
- **Search** (Buscar) sobre texto seleccionado abre tu navegador en Google con ese texto.
- `config.json` contiene comandos que se ejecutan cuando los eliges. No uses uno de alguien en quien no confíes.

Los detalles y cómo informar de un problema están en [SECURITY.md](../../SECURITY.md).

## Desinstalación

Para macOS y Linux, consulta las páginas de instalación de arriba. En Windows:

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

- Los iconos son de la biblioteca de iconos propia del proyecto, con licencia MIT.
- El texto del sitio web usa [Geist y Geist Mono](https://github.com/vercel/geist-font), bajo la SIL Open Font License 1.1 ([texto](../../site/fonts/LICENSE-Geist.txt)).
- El conversor usa [FFmpeg](https://ffmpeg.org), sin modificar, bajo la GNU Lesser General Public License, versión 2.1 o posterior. Su código fuente es [ffmpeg-9.1.tar.xz](https://ffmpeg.org/releases/ffmpeg-9.1.tar.xz), y cada versión incluye el código fuente en `Whirl-<version>-media-sources.zip`.
- FFmpeg incluye otras bibliotecas, cada una con su propia licencia.
- Los complementos no forman parte del instalador; los descargas en Ajustes. Son yt-dlp (GPL-3.0-or-later), QuickJS-NG (MIT), Real-ESRGAN-ncnn-vulkan (MIT), los modelos Real-ESRGAN (BSD-3-Clause) y 4xHFA2k de Philip Hofmann (CC BY 4.0, convertido a ncnn).
- En Linux, el vídeo H.264 se crea con la biblioteca OpenH264 de Cisco, un complemento que descargas en la página **Add-ons**. OpenH264 Video Codec provided by Cisco Systems, Inc. Tiene licencia BSD, con la licencia de patentes H.264 de Cisco para uso personal y no remunerado.
- Todas las demás licencias están en `THIRD-PARTY-NOTICES.txt`, que se instala con Whirl. La opción **Licences** (Licencias) del menú de la bandeja lo abre.
- Whirl se inspira en Kando y Arc. No está afiliado a ellos, ni a Microsoft ni a Apple, ni cuenta con su respaldo. Windows es una marca de Microsoft, macOS de Apple y Linux de Linus Torvalds.
