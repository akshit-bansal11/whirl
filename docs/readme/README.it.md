<!-- source: sha256:c6927e65d5cf -->
<h1 align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="../../assets/brand/whirl/whirl-wordmark-dark.svg"><img src="../../assets/brand/whirl/whirl-wordmark-light.svg" width="300" alt="Whirl"></picture></h1>

<p align="center">Un menu rotondo per Windows che si apre al puntatore del mouse: apri app, esegui comandi, agisci sul testo selezionato e converti file.</p>

<p align="center">
<a href="https://github.com/akshit-bansal11/whirl/actions/workflows/ci.yml"><img src="https://github.com/akshit-bansal11/whirl/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
<a href="https://github.com/akshit-bansal11/whirl/releases/latest"><img src="https://img.shields.io/github/v/release/akshit-bansal11/whirl" alt="Ultima versione"></a>
<a href="https://github.com/akshit-bansal11/whirl/releases"><img src="https://img.shields.io/github/downloads/akshit-bansal11/whirl/total" alt="Download totali"></a>
<a href="../../LICENSE"><img src="https://img.shields.io/github/license/akshit-bansal11/whirl" alt="Licenza"></a>
<img src="https://img.shields.io/badge/platform-Windows%2010%20and%2011-informational" alt="Piattaforma: Windows 10 e 11">
<a href="https://akshit-bansal11.github.io/whirl/"><img src="https://img.shields.io/badge/website-akshit--bansal11.github.io%2Fwhirl-black" alt="Sito web"></a>
</p>

<!-- languages:start -->
<p align="center"><a href="../../README.md">English</a> · <a href="README.ar.md">العربية</a> · <a href="README.de.md">Deutsch</a> · <a href="README.es.md">Español</a> · <a href="README.fr.md">Français</a> · <a href="README.hi.md">हिन्दी</a> · <a href="README.it.md">Italiano</a> · <a href="README.ja.md">日本語</a> · <a href="README.ko.md">한국어</a> · <a href="README.nl.md">Nederlands</a> · <a href="README.pl.md">Polski</a> · <a href="README.pt-BR.md">Português (Brasil)</a> · <a href="README.ru.md">Русский</a> · <a href="README.tr.md">Türkçe</a> · <a href="README.zh-CN.md">简体中文</a></p>
<p align="center">Tradotto con l'aiuto dell'IA. Il <a href="../../README.md">README in inglese</a> è la versione più recente.</p>
<!-- languages:end -->

<p align="center"><img src="../../assets/wheel-full.png" width="520" alt="La ruota di Whirl: da 1 a 10 elementi che riempiono il cerchio, per app, cartelle, comandi e altro ancora."></p>

## Perché Whirl

Le cose che usi più spesso sono a un tasto e un movimento di distanza, ovunque sia il puntatore. Tieni premuto **Alt+Q**, punta e rilascia. Puoi convertire i file che stai trascinando in un altro formato sulla stessa ruota, direttamente sul tuo PC.

## Funzionalità

- Apri app, file, cartelle e siti web, esegui comandi e invia scorciatoie da tastiera.
- Sottomenu: un elemento può contenerne fino ad altri 10, e ciascuno di questi fino a 5 su un terzo livello.
- Una ruota diversa per il testo selezionato e una per ogni app che scegli.
- Un convertitore integrato: trascina i file su un formato.
- Le tue icone. Le app mostrano la propria icona e i siti web mostrano la propria.
- Una finestra delle impostazioni in cui la ruota stessa funge da editor.

<details>
<summary><b>Altre funzionalità</b></summary>

- Usalo con il mouse o con la tastiera. Digita per cercare.
- Fino a 8 ruote di uso quotidiano, tra cui passi con Page Up e Page Down, e fino a 32 ruote per singole app. È inclusa una ruota per VS Code.
- Le azioni difficili da annullare, come Restart (riavvio), si eseguono solo mentre le tieni premute.
- Segue i temi a contrasto di Windows.
- Offre altre 143 icone tra cui scegliere oltre al set iniziale.
- Le tue icone possono provenire da un file SVG, da codice SVG incollato o da un'immagine.
- Scritto in Rust. Disegna direttamente con Windows, quindi non contiene un motore web.

</details>

Misurato sulle macchine Windows di GitHub al commit `02d6440`: programma di installazione 8.3 MB (8,330,304 byte), installato 29.8 MB (29,846,424 byte), 5.2 MB di memoria privata a riposo; la ruota si apre in 22.8 ms (mediana) e 24.2 ms (95 % delle aperture). Sul tuo PC i valori saranno diversi.

## Installazione

Whirl richiede Windows 10 (versione 1607 o successiva) o Windows 11, a 64 bit.

1. Scarica `Whirl-<version>-x64-setup.exe` dalla [pagina delle release](https://github.com/akshit-bansal11/whirl/releases/latest).
2. Avvialo. Il programma di installazione non è firmato digitalmente (code-signed), quindi Windows potrebbe mostrare **Windows ha protetto il PC**. Significa che Windows non conosce l'editore. Se ti fidi del file, scegli **Ulteriori informazioni** e poi **Esegui comunque**.

Si installa solo per il tuo utente e non richiede i privilegi di amministratore. Whirl compare poi nell'area di notifica, accanto all'orologio. Fai clic sulla sua icona per aprire la ruota oppure fai clic con il tasto destro per il menu. Se è in esecuzione una versione precedente di Whirl, chiudila da quel menu prima di installare.

Per verificare prima il file, confronta la sua impronta con la riga in `SHA256SUMS` della stessa release:

```powershell
Get-FileHash .\Whirl-<version>-x64-setup.exe -Algorithm SHA256
```

Con [GitHub CLI](https://cli.github.com) puoi anche verificare che il file sia stato compilato da questo repository:

```powershell
gh attestation verify .\Whirl-<version>-x64-setup.exe --repo akshit-bansal11/whirl
```

## Avvio rapido

1. Tieni premuto **Alt+Q**. La ruota si apre al puntatore del mouse.
2. Punta verso un posto oppure usa i tasti freccia.
3. Rilascia per sceglierlo. Vanno bene anche un clic o **Enter**. I posti con un sottomenu aprono un secondo anello.
4. Rilascia al centro, oppure premi **Escape**, per chiudere la ruota.
5. Seleziona del testo e tieni premuto di nuovo **Alt+Q**. Si apre una ruota dedicata a quel testo.

Questa è la modalità **Quick**. Nella modalità **Manual**, da scegliere in **How to pick** nelle impostazioni, premi **Alt+Q** una volta e poi fai clic.

Tutti i tasti sono nella [guida utente](../USER-GUIDE.md#keys).

## Trascina per convertire

1. Inizia a trascinare uno o più file in Esplora file. Tieni premuto il pulsante del mouse.
2. Premi **Alt+Q**. La ruota mostra in quali formati possono essere convertiti.
3. La ruota prende subito i file: rilascia il pulsante del mouse e scegli un formato.

I nuovi file vengono salvati accanto agli originali. Gli originali non vengono modificati e nulla viene sovrascritto. Funziona con immagini, PDF, video, audio, sottotitoli, documenti, fogli di calcolo, dati, archivi, e-book, caratteri, modelli 3D, mappe, contatti e disegni. L'[elenco completo dei formati](../USER-GUIDE.md#what-it-converts) e i limiti sono nella guida utente.

## Ingrandisci le immagini

Rendi un'immagine 2, 4, 8 o 16 volte più larga e più alta con un modello di IA che funziona sul tuo PC. Scarica un modello in Impostazioni, pagina **Add-ons** (Componenti aggiuntivi), poi scegli **Upscale** (Ingrandisci) nella pagina **Tools** (Strumenti) della ruota del convertitore. Serve una scheda grafica con Vulkan e il risultato ha al massimo 268 megapixel.

## Scarica da un link

Trascina un link e premi **Alt+Q**: la ruota lo prende. Salva il video come MP4, WEBM o MKV, nelle qualità disponibili per il link, oppure solo l'audio come MP3, M4A o Opus, o i sottotitoli. Usa yt-dlp, che scarichi in Impostazioni, pagina **Add-ons**. Scarica solo ciò che hai il diritto di scaricare; molti siti lo vietano nei loro termini.

## Impostazioni

Fai clic con il tasto destro sull'icona nell'area di notifica e scegli **Settings** (Impostazioni). Trascini un riquadro, come App, Website (sito web) o Submenu (sottomenu), su un posto della ruota, trascini i posti per spostarli e ne rilasci uno sul **Bin** (Cestino) per rimuoverlo. Anche file, programmi e link web possono essere rilasciati su un posto. Puoi anche cambiare la scorciatoia, attivare **Start with Windows** (Avvia con Windows) e impostare come vengono salvati i file convertiti. Le modifiche si salvano da sole e **Undo** (Annulla) annulla le modifiche alle tue ruote una alla volta.

La prima volta che avvii Whirl, le app sulla ruota che hanno l'icona standard o un semplice cerchio ricevono la propria icona. Un'icona scelta da te non viene mai sostituita.

## Documentazione

- [Guida utente](../USER-GUIDE.md): tutto quello che puoi fare.
- [Architettura](../ARCHITECTURE.md): come è costruito Whirl.
- [Sviluppo](../DEVELOPING.md): compilazione, test e rilascio.
- [Cronologia delle modifiche](../../CHANGELOG.md): cosa contiene ogni versione.

## Sicurezza e privacy

- Nessun account e nessun tracciamento. Whirl non si aggiorna da solo; gli strumenti di download hanno un pulsante **Update** (Aggiorna).
- I tuoi file vengono convertiti e ingranditi sul tuo PC. Non vengono caricati online.
- Whirl si collega a internet da solo per una sola cosa: l'icona di un sito web che hai aggiunto alla ruota, richiesta a quel sito web. Puoi disattivare questa opzione.
- Un componente aggiuntivo viene scaricato solo quando premi **Download** (Scarica) o **Update**. Un link viene consultato solo dopo che la ruota lo ha preso.
- **Search** (Cerca) sul testo selezionato apre il browser su Google con quel testo.
- `config.json` contiene comandi che vengono eseguiti quando li scegli. Non usarne uno di qualcuno di cui non ti fidi.

I dettagli e come segnalare un problema si trovano in [SECURITY.md](../../SECURITY.md).

## Disinstallazione

1. Fai clic con il tasto destro sull'icona nell'area di notifica e scegli **Quit** (Esci).
2. Apri **Impostazioni** di Windows, poi **App**, poi **App installate**.
3. Trova **Whirl** e scegli **Disinstalla**.

Le tue impostazioni restano. Per rimuoverle, elimina la cartella `%APPDATA%\Whirl`.

## Contribuire

- Un bug o qualcosa che Whirl dovrebbe fare: [apri una segnalazione](https://github.com/akshit-bansal11/whirl/issues/new/choose).
- Un problema di sicurezza: segnalalo in privato, come indicato in [SECURITY.md](../../SECURITY.md).
- Codice: leggi [CONTRIBUTING.md](../../CONTRIBUTING.md). Tutti rispettano il [codice di condotta](../../CODE_OF_CONDUCT.md).

## Supporto

Whirl è gratuito. Se ti è utile e vuoi dimostrarlo con un contributo economico, ci sono tre modi:

- **[Ko-fi](https://ko-fi.com/akshit_bansal11)**, da qualsiasi paese.
- **[PayPal](https://paypal.me/AkshitBansal141)**, da qualsiasi paese.
- **UPI**, da qualsiasi app UPI in India: `artistbansal2004@okaxis`

Una stella, una segnalazione di bug o parlarne con qualcuno aiuta altrettanto.

## Licenza

[MIT](../../LICENSE).

## Riconoscimenti

- Icone dalla libreria di icone del progetto. Alcune sono ridisegnate da [Lucide](https://lucide.dev) (ISC), in parte derivate da [Feather](https://github.com/feathericons/feather) (MIT).
- Il convertitore usa [FFmpeg](https://ffmpeg.org), senza modifiche, sotto la GNU Lesser General Public License, versione 2.1 o successiva. Il codice sorgente è [ffmpeg-9.1.tar.xz](https://ffmpeg.org/releases/ffmpeg-9.1.tar.xz) e ogni release include i sorgenti in `Whirl-<version>-media-sources.zip`.
- FFmpeg include LAME, libopus, libvorbis, libogg, libvpx, libwebp, dav1d, zlib e il runtime mingw-w64, ciascuno sotto la propria licenza.
- I componenti aggiuntivi non fanno parte del programma di installazione; li scarichi in Impostazioni. Sono yt-dlp (GPL-3.0-or-later), QuickJS-NG (MIT), Real-ESRGAN-ncnn-vulkan (MIT), i modelli Real-ESRGAN (BSD-3-Clause) e 4xHFA2k di Philip Hofmann (CC BY 4.0, convertito in ncnn).
- Tutte le altre licenze si trovano in `THIRD-PARTY-NOTICES.txt`, installato insieme a Whirl. La voce **Licences** (Licenze) del menu nell'area di notifica lo apre.
- Whirl è ispirato a Kando e Arc. Non è affiliato né approvato da nessuno dei due, né da Microsoft. Windows è un marchio di Microsoft.
