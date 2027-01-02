<!-- source: sha256:c39565116053 -->
<h1 align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="../../assets/brand/whirl/whirl-wordmark-dark.svg"><img src="../../assets/brand/whirl/whirl-wordmark-light.svg" width="300" alt="Whirl"></picture></h1>

<p align="center">Un menu circolare per Windows, macOS e Linux che si apre al puntatore del mouse: apri app, esegui comandi, agisci sul testo selezionato e converti file.</p>

<p align="center">
<a href="https://github.com/akshit-bansal11/whirl/actions/workflows/ci.yml"><img src="https://github.com/akshit-bansal11/whirl/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
<a href="https://github.com/akshit-bansal11/whirl/releases/latest"><img src="https://img.shields.io/github/v/release/akshit-bansal11/whirl" alt="Ultima versione"></a>
<a href="https://github.com/akshit-bansal11/whirl/releases"><img src="https://img.shields.io/github/downloads/akshit-bansal11/whirl/total" alt="Download totali"></a>
<a href="../../LICENSE"><img src="https://img.shields.io/github/license/akshit-bansal11/whirl" alt="Licenza"></a>
<img src="https://img.shields.io/badge/platform-Windows%20%7C%20macOS%20%7C%20Linux-informational" alt="Piattaforme: Windows, macOS, Linux">
<a href="https://akshit-bansal11.github.io/whirl/"><img src="https://img.shields.io/badge/website-akshit--bansal11.github.io%2Fwhirl-black" alt="Sito web"></a>
</p>

<!-- languages:start -->
<p align="center"><a href="../../README.md">English</a> · <a href="README.ar.md">العربية</a> · <a href="README.de.md">Deutsch</a> · <a href="README.es.md">Español</a> · <a href="README.fr.md">Français</a> · <a href="README.hi.md">हिन्दी</a> · <a href="README.it.md">Italiano</a> · <a href="README.ja.md">日本語</a> · <a href="README.ko.md">한국어</a> · <a href="README.nl.md">Nederlands</a> · <a href="README.pl.md">Polski</a> · <a href="README.pt-BR.md">Português (Brasil)</a> · <a href="README.ru.md">Русский</a> · <a href="README.tr.md">Türkçe</a> · <a href="README.zh-CN.md">简体中文</a></p>
<p align="center">Tradotto con l'aiuto dell'IA. Il <a href="../../README.md">README in inglese</a> è la versione più recente.</p>
<!-- languages:end -->

<p align="center"><img src="../../assets/wheel-full.png" width="520" alt="La ruota di Whirl: da 1 a 10 elementi che riempiono il cerchio, per app, cartelle, comandi e altro ancora."></p>

## Perché Whirl

Le cose che usi spesso sono a un tasto e un movimento, ovunque sia il puntatore. Tieni premuto **Alt+Q** (**Option+Q** su Mac), punta e rilascia. I file che stai trascinando possono cambiare formato sulla stessa ruota, sul tuo computer.

## Funzioni

- Apri app, file, cartelle e siti web, esegui comandi e premi scorciatoie.
- Una ruota contiene da 1 a 10 voci, che riempiono il cerchio. Una voce può aprirne fino a 10, e ognuna di queste fino a 5 su un terzo livello.
- Le cifre da 1 a 9 e 0 scelgono le dieci posizioni.
- Convertitore integrato: trascina i file su un formato.
- Una ruota diversa per il testo selezionato e una per ogni app che scegli.
- Icone in tre spessori di linea, icone tue e quelle dei tuoi siti; su Windows e macOS anche quelle delle tue app.
- Una finestra delle impostazioni in cui la ruota stessa è l'editor, e il gruppo **Look** (aspetto) per carattere, dimensioni e spessore delle icone.

<details>
<summary><b>Altro sulle funzioni</b></summary>

- Si usa con il mouse o la tastiera. Scrivi per cercare.
- Fino a 8 ruote di tutti i giorni, che cambi con Page Up e Page Down, e fino a 32 ruote per singole app. Su Windows è inclusa una ruota per VS Code.
- Le azioni difficili da annullare, come Restart (riavvia), si eseguono solo mentre le tieni premute.
- Le tue icone possono venire da un file SVG, da codice SVG incollato o da un'immagine.
- Scritto in Rust. Disegna da sé la sua ruota, quindi dentro non c'è alcun motore web.

</details>

<p align="center"><img src="../../assets/editor.png" width="720" alt="La finestra delle impostazioni su Windows: la ruota stessa è l'editor."></p>

<p align="center"><img src="../../assets/look.png" width="390" alt="Il gruppo Look su Windows: anteprima della ruota con carattere, dimensione del testo, della ruota e delle icone e spessore."> <img src="../../assets/converter.png" width="390" alt="La ruota del convertitore per un'immagine JPG, con i formati possibili."></p>

Misurato sulle macchine Windows di GitHub al commit `4739d12`: installer di 8.5 MB (8,468,848 byte), 30.3 MB installato (30,301,409 byte), 5.1 MB di memoria privata a riposo, e la ruota si apre in 17.6 ms (mediana di 11 aperture; la prima dopo l'avvio ha richiesto 85.5 ms). Sul tuo PC i valori saranno diversi. Per macOS e Linux non ci sono dati di questo tipo.

## Installazione

Le versioni per macOS e Linux sono state controllate solo da test automatici, non da persone su computer veri. Tutti e tre i sistemi hanno la stessa finestra delle impostazioni, in cui la ruota stessa è l'editor.

### Windows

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

### macOS

Whirl richiede macOS 11 o successivo, su Apple silicon o Intel. Scarica `Whirl-<version>-macos-universal.dmg` dalla [pagina delle versioni](https://github.com/akshit-bansal11/whirl/releases/latest) e trascina **Whirl** in **Applicazioni**.

Whirl non è autenticato (notarized) da Apple, quindi macOS non lo apre subito. Se ti fidi del file:

1. Prova ad aprire Whirl e chiudi l'avviso. Non spostare Whirl nel Cestino.
2. Apri **Impostazioni di Sistema**, poi **Privacy e sicurezza**.
3. Scorri in basso, fai clic su **Apri comunque**, poi su **Apri**.

Altro in [Installare Whirl su macOS](../INSTALL-MACOS.md).

### Linux

Ci sono file `.deb`, `.rpm` e `.tar.gz` per x64 e arm64. Whirl funziona su X11 e su Wayland con KDE Plasma, GNOME o sway, dove alcune azioni non funzionano ancora. Vedi [Installare Whirl su Linux](../INSTALL-LINUX.md).

## Avvio rapido

1. Tieni premuto **Alt+Q**. La ruota si apre al puntatore del mouse.
2. Punta una voce, usa le frecce o premi il suo numero (da 1 a 9, e 0 per la decima).
3. Rilascia per sceglierla. Vanno bene anche un clic o **Enter**. Una voce con un sottomenu apre un secondo anello.
4. Rilascia al centro, oppure premi **Escape**, per chiudere la ruota.
5. Seleziona del testo e tieni premuto di nuovo **Alt+Q**. Si apre una ruota dedicata a quel testo.

Questa è la modalità **Quick**. Nella modalità **Manual**, da scegliere in **How to pick** nelle impostazioni, premi **Alt+Q** una volta e poi fai clic.

Tutti i tasti sono nella [guida utente](../USER-GUIDE.md#keys).

## Trascina per convertire

1. Inizia a trascinare uno o più file nel tuo gestore di file. Tieni premuto il pulsante del mouse.
2. Premi **Alt+Q**. La ruota mostra in quali formati possono essere convertiti.
3. Rilascia il pulsante del mouse e scegli un formato. Su Mac, e su Linux con Wayland, muovi prima un poco il puntatore, così la ruota vede i file.

I nuovi file vengono salvati accanto agli originali. Gli originali non vengono modificati e nulla viene sovrascritto. Funziona con immagini, PDF, video, audio, sottotitoli, documenti, fogli di calcolo, dati, archivi, e-book, caratteri, modelli 3D, mappe, contatti e disegni. L'[elenco completo dei formati](../USER-GUIDE.md#what-it-converts) e i limiti sono nella guida utente.

## Ingrandisci le immagini

Su Windows, macOS e Linux x64. Rendi un'immagine 2, 4, 8 o 16 volte più larga e alta con un modello di IA che gira sul tuo PC. Scarica un modello nelle impostazioni, pagina **Add-ons** (componenti aggiuntivi), poi scegli **Upscale** (ingrandisci) nella pagina **Edit** (modifica) della ruota del convertitore. Serve una scheda grafica con Vulkan, e il risultato ha al massimo 268 megapixel.

## Scarica da un link

Trascina un link e premi **Alt+Q**: la ruota lo prende. Salva il video come MP4, WEBM o MKV, nelle qualità offerte dal link, oppure solo l'audio come MP3, M4A o Opus, oppure i sottotitoli. Usa yt-dlp, che scarichi nelle impostazioni, pagina **Add-ons**. Scarica solo ciò che hai il diritto di scaricare; molti siti lo vietano nelle loro condizioni.

## Impostazioni

Apri il menu dell'icona nell'area di notifica (nella barra dei menu su un Mac) e scegli **Settings** (impostazioni). Trascini un riquadro, come App, Website o Submenu (sottomenu), sulla ruota, oppure premi **Add item** (aggiungi voce), trascini le voci per spostarle e ne lasci una su **Bin** (cestino) per toglierla. Sulla ruota puoi lasciare anche file, programmi e link web. In **Look**, nella pagina **General**, imposti carattere, dimensione del testo, della ruota e delle icone e il loro spessore. Puoi anche cambiare la scorciatoia, attivare **Start with Windows** (avvia con Windows; su macOS e Linux **Start at login**) e decidere come salvare i file convertiti. Le modifiche si salvano da sole, e **Undo** (annulla) ripristina le modifiche alle ruote una alla volta.

Su Windows, al primo avvio di Whirl, le app sulla ruota che hanno l'icona standard o un semplice cerchio ricevono la propria icona. Un'icona scelta da te non viene mai sostituita.

## Documentazione

- [Guida utente](../USER-GUIDE.md): tutto quello che puoi fare.
- [Architettura](../ARCHITECTURE.md): come è costruito Whirl.
- [Sviluppo](../DEVELOPING.md): compilazione, test e rilascio.
- [Cronologia delle modifiche](../../CHANGELOG.md): cosa contiene ogni versione.

## Sicurezza e privacy

- Nessun account e nessun tracciamento. Whirl non si aggiorna da solo; gli strumenti di download hanno un pulsante **Update** (Aggiorna).
- I tuoi file vengono convertiti sul tuo computer. Non vengono caricati da nessuna parte.
- Whirl va in rete da solo per una sola cosa: l'icona di un sito web che hai messo sulla ruota, chiesta a quel sito. Puoi disattivarlo nelle impostazioni.
- Un componente aggiuntivo viene scaricato solo quando premi **Download** (Scarica) o **Update**. Un link viene consultato solo dopo che la ruota lo ha preso.
- **Search** (Cerca) sul testo selezionato apre il browser su Google con quel testo.
- `config.json` contiene comandi che vengono eseguiti quando li scegli. Non usarne uno di qualcuno di cui non ti fidi.

I dettagli e come segnalare un problema si trovano in [SECURITY.md](../../SECURITY.md).

## Disinstallazione

Per macOS e Linux vedi le pagine di installazione qui sopra. Su Windows:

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

- Le icone vengono dalla libreria di icone del progetto, con licenza MIT.
- Il testo del sito è composto in [Geist e Geist Mono](https://github.com/vercel/geist-font), con la SIL Open Font License 1.1 ([testo](../../site/fonts/LICENSE-Geist.txt)).
- Il convertitore usa [FFmpeg](https://ffmpeg.org), senza modifiche, sotto la GNU Lesser General Public License, versione 2.1 o successiva. Il codice sorgente è [ffmpeg-9.1.tar.xz](https://ffmpeg.org/releases/ffmpeg-9.1.tar.xz) e ogni release include i sorgenti in `Whirl-<version>-media-sources.zip`.
- FFmpeg include altre librerie, ognuna con la propria licenza.
- I componenti aggiuntivi non fanno parte del programma di installazione; li scarichi in Impostazioni. Sono yt-dlp (GPL-3.0-or-later), QuickJS-NG (MIT), Real-ESRGAN-ncnn-vulkan (MIT), i modelli Real-ESRGAN (BSD-3-Clause) e 4xHFA2k di Philip Hofmann (CC BY 4.0, convertito in ncnn).
- Su Linux, il video H.264 è creato con la libreria OpenH264 di Cisco, un componente aggiuntivo che scarichi nella pagina **Add-ons**. OpenH264 Video Codec provided by Cisco Systems, Inc. È sotto licenza BSD, con la licenza di brevetto H.264 di Cisco per uso personale e non retribuito.
- Tutte le altre licenze si trovano in `THIRD-PARTY-NOTICES.txt`, installato insieme a Whirl. La voce **Licences** (Licenze) del menu nell'area di notifica lo apre.
- Whirl si ispira a Kando e Arc. Non è affiliato né a loro, né a Microsoft, né ad Apple, e non è approvato da loro. Windows è un marchio di Microsoft, macOS di Apple, Linux di Linus Torvalds.
