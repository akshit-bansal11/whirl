<!-- source: sha256:c6927e65d5cf -->
<h1 align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="../../assets/brand/whirl/whirl-wordmark-dark.svg"><img src="../../assets/brand/whirl/whirl-wordmark-light.svg" width="300" alt="Whirl"></picture></h1>

<p align="center">Windows için fare işaretçinizin olduğu yerde açılan yuvarlak menü: uygulama açın, komut çalıştırın, seçili metin üzerinde işlem yapın ve dosya dönüştürün.</p>

<p align="center">
<a href="https://github.com/akshit-bansal11/whirl/actions/workflows/ci.yml"><img src="https://github.com/akshit-bansal11/whirl/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
<a href="https://github.com/akshit-bansal11/whirl/releases/latest"><img src="https://img.shields.io/github/v/release/akshit-bansal11/whirl" alt="Son sürüm"></a>
<a href="https://github.com/akshit-bansal11/whirl/releases"><img src="https://img.shields.io/github/downloads/akshit-bansal11/whirl/total" alt="Toplam indirme"></a>
<a href="../../LICENSE"><img src="https://img.shields.io/github/license/akshit-bansal11/whirl" alt="Lisans"></a>
<img src="https://img.shields.io/badge/platform-Windows%2010%20and%2011-informational" alt="Platform: Windows 10 ve 11">
<a href="https://akshit-bansal11.github.io/whirl/"><img src="https://img.shields.io/badge/website-akshit--bansal11.github.io%2Fwhirl-black" alt="Web sitesi"></a>
</p>

<!-- languages:start -->
<p align="center"><a href="../../README.md">English</a> · <a href="README.ar.md">العربية</a> · <a href="README.de.md">Deutsch</a> · <a href="README.es.md">Español</a> · <a href="README.fr.md">Français</a> · <a href="README.hi.md">हिन्दी</a> · <a href="README.it.md">Italiano</a> · <a href="README.ja.md">日本語</a> · <a href="README.ko.md">한국어</a> · <a href="README.nl.md">Nederlands</a> · <a href="README.pl.md">Polski</a> · <a href="README.pt-BR.md">Português (Brasil)</a> · <a href="README.ru.md">Русский</a> · <a href="README.tr.md">Türkçe</a> · <a href="README.zh-CN.md">简体中文</a></p>
<p align="center">Yapay zeka yardımıyla çevrildi. En günceli <a href="../../README.md">İngilizce README</a> dosyasıdır.</p>
<!-- languages:end -->

<p align="center"><img src="../../assets/wheel-full.png" width="520" alt="Whirl çarkı: uygulamalar, klasörler, komutlar ve daha fazlası için çemberi dolduran 1 ila 10 öğe."></p>

## Neden Whirl

Sık kullandığınız şeyler, işaretçiniz nerede olursa olsun bir tuş ve bir hareket uzağınızdadır. **Alt+Q** tuşlarını basılı tutun, üzerine gelin ve bırakın. Sürüklediğiniz dosyaları aynı çarkta, kendi bilgisayarınızda başka bir biçime dönüştürebilirsiniz.

## Özellikler

- Uygulama, dosya, klasör ve web sitesi açın; komut çalıştırın ve kısayol tuşlarına basın.
- Alt menüler: bir öğe 10 öğe daha barındırabilir; bunların her biri de üçüncü düzeyde 5 öğeye kadar alabilir.
- Seçili metin için ayrı bir çark ve seçtiğiniz her uygulama için birer çark.
- Yerleşik dönüştürücü: dosyaları bir biçimin üzerine sürükleyin.
- Kendi simgeleriniz. Uygulamalar kendi simgesini, web siteleri de kendi simgesini gösterir.
- Çarkın kendisinin düzenleyici olduğu bir ayarlar penceresi.

<details>
<summary><b>Özellikler hakkında daha fazlası</b></summary>

- Fareyle ya da klavyeyle kullanın. Aramak için yazın.
- Günlük kullanım için, Page Up ve Page Down ile geçiş yapabileceğiniz en fazla 8 çark ve tek tek uygulamalar için en fazla 32 çark. VS Code için bir çark dahildir.
- Restart (Yeniden başlat) gibi geri alınması zor eylemler yalnızca basılı tuttuğunuzda çalışır.
- Windows kontrast temalarına uyum sağlar.
- İlk sete ek olarak seçebileceğiniz 143 simge daha vardır.
- Kendi simgeleriniz bir SVG dosyasından, yapıştırılmış SVG kodundan ya da bir görselden gelebilir.
- Rust ile yazılmıştır. Doğrudan Windows ile çizim yapar, içinde web motoru yoktur.

</details>

GitHub'ın Windows makinelerinde `02d6440` commit'inde ölçülmüştür: yükleyici 8.3 MB (8,330,304 bayt), kurulu boyut 29.8 MB (29,846,424 bayt), boştayken 5.2 MB özel bellek; çark 22.8 ms'de (ortanca) ve 24.2 ms'de (açılışların %95'i) açılır. Kendi bilgisayarınızda değerler farklı olabilir.

## Kurulum

Whirl, 64 bit Windows 10 (sürüm 1607 veya üzeri) ya da Windows 11 gerektirir.

1. [Sürümler sayfasından](https://github.com/akshit-bansal11/whirl/releases/latest) `Whirl-<version>-x64-setup.exe` dosyasını indirin.
2. Çalıştırın. Yükleyici kod imzalı değildir; bu yüzden Windows **Windows kişisel bilgisayarınızı korudu** uyarısını gösterebilir. Bu, Windows'un yayıncıyı tanımadığı anlamına gelir. Dosyaya güveniyorsanız **Ek bilgi** ve ardından **Yine de çalıştır** seçeneğini seçin.

Yalnızca kendi kullanıcınız için kurulur ve yönetici izni istemez. Ardından Whirl, saatin yanındaki sistem tepsisinde durur. Çarkı açmak için simgesine tıklayın veya menü için sağ tıklayın. Eski bir Whirl çalışıyorsa kurulumdan önce o menüden kapatın.

Dosyayı önce kontrol etmek isterseniz parmak izini aynı sürümdeki `SHA256SUMS` dosyasındaki satırla karşılaştırın:

```powershell
Get-FileHash .\Whirl-<version>-x64-setup.exe -Algorithm SHA256
```

[GitHub CLI](https://cli.github.com) ile dosyanın bu depo tarafından derlendiğini de doğrulayabilirsiniz:

```powershell
gh attestation verify .\Whirl-<version>-x64-setup.exe --repo akshit-bansal11/whirl
```

## Hızlı başlangıç

1. **Alt+Q** tuşlarını basılı tutun. Çark işaretçinizin olduğu yerde açılır.
2. Bir yuvaya gelin veya ok tuşlarına basın.
3. Seçmek için tuşları bırakın. Tıklamak ya da **Enter** de olur. Alt menüsü olan yuvalar ikinci bir halka açar.
4. Çarkı kapatmak için tuşları ortada bırakın veya **Escape** tuşuna basın.
5. Biraz metin seçip tekrar **Alt+Q** tuşlarını basılı tutun. O metin için bir çark açılır.

Bu **Quick** modudur. Ayarlardaki **How to pick** altından seçilen **Manual** modunda **Alt+Q** tuşlarına bir kez basar, sonra tıklarsınız.

Tüm tuşlar [kullanıcı kılavuzunda](../USER-GUIDE.md#keys) yer alır.

## Dönüştürmek için sürükleyin

1. Dosya Gezgini'nde bir veya daha fazla dosyayı sürüklemeye başlayın. Fare düğmesini basılı tutun.
2. **Alt+Q** tuşlarına basın. Çark, bu dosyaların hangi biçimlere dönüştürülebileceğini gösterir.
3. Çark dosyaları hemen alır: fare düğmesini bırakın ve bir biçim seçin.

Yeni dosyalar orijinallerin yanına kaydedilir. Orijinaller değiştirilmez ve hiçbir dosyanın üzerine yazılmaz. Görseller, PDF, video, ses, altyazı, belgeler, tablolar, veri, arşivler, e-kitaplar, yazı tipleri, 3D modeller, haritalar, kişiler ve çizimlerle çalışır. [Biçimlerin tam listesi](../USER-GUIDE.md#what-it-converts) ve sınırlamalar kullanıcı kılavuzundadır.

## Görselleri büyütme

Bilgisayarınızda çalışan bir yapay zeka modeliyle bir görseli eni ve boyu 2, 4, 8 veya 16 kat olacak şekilde büyütün. Ayarlar'daki **Add-ons** (Eklentiler) sayfasından bir model indirin, ardından dönüştürücü çarkının **Tools** (Araçlar) sayfasında **Upscale** (Büyüt) seçeneğini seçin. Vulkan destekli bir ekran kartı gerekir ve sonuç en fazla 268 megapiksel olur.

## Bağlantıdan indirme

Bir bağlantıyı sürükleyip **Alt+Q** tuşlarına basın: çark onu alır. Videoyu bağlantıda bulunan kalitelerde MP4, WEBM veya MKV olarak, yalnızca sesini MP3, M4A veya Opus olarak ya da altyazılarını kaydedin. Bunun için Ayarlar'daki **Add-ons** sayfasından indirdiğiniz yt-dlp kullanılır. Yalnızca hakkınız olan içerikleri indirin; birçok site bunu koşullarında yasaklar.

## Ayarlar

Sistem tepsisindeki simgeye sağ tıklayın ve **Settings** (Ayarlar) seçeneğini seçin. App (Uygulama), Website (Web sitesi) veya Submenu (Alt menü) gibi bir kutucuğu çarktaki bir yuvaya sürükleyebilir, yuvaları sürükleyerek taşıyabilir ve birini kaldırmak için **Bin** (Çöp) üzerine bırakabilirsiniz. Dosyalar, programlar ve web bağlantıları da bir yuvaya bırakılabilir. Ayrıca kısayolu değiştirebilir, **Start with Windows** (Windows ile başlat) seçeneğini açabilir ve dönüştürülen dosyaların nasıl kaydedileceğini ayarlayabilirsiniz. Değişiklikler kendiliğinden kaydedilir ve **Undo** (Geri Al) çarklarınızdaki değişiklikleri tek tek geri alır.

Whirl ilk kez çalıştığında çarkta standart simgesi veya düz daire olan uygulamalar kendi simgesini alır. Sizin seçtiğiniz bir simge asla değiştirilmez.

## Belgeler

- [Kullanıcı kılavuzu](../USER-GUIDE.md): yapabileceğiniz her şey.
- [Mimari](../ARCHITECTURE.md): Whirl'ün nasıl oluşturulduğu.
- [Geliştirme](../DEVELOPING.md): derleme, test ve sürüm yayınlama.
- [Değişiklik günlüğü](../../CHANGELOG.md): her sürümde neler olduğu.

## Güvenlik ve gizlilik

- Hesap yok ve izleme yok. Whirl kendini güncellemez; indirme araçlarında bir **Update** (Güncelle) düğmesi vardır.
- Dosyalarınız kendi bilgisayarınızda dönüştürülür ve büyütülür. Hiçbir yere yüklenmezler.
- Whirl kendi başına tek bir şey için internete bağlanır: çarka eklediğiniz bir web sitesinin simgesini o siteden ister. Bunu kapatabilirsiniz.
- Bir eklenti yalnızca **Download** (İndir) veya **Update** düğmesine bastığınızda alınır. Bir bağlantı yalnızca çark onu aldıktan sonra sorgulanır.
- Seçili metin üzerinde **Search** (Ara), o metinle tarayıcınızda Google'ı açar.
- `config.json`, seçtiğinizde çalışan komutlar içerir. Güvenmediğiniz birinden gelen dosyayı kullanmayın.

Ayrıntılar ve bir sorunu nasıl bildireceğiniz [SECURITY.md](../../SECURITY.md) dosyasındadır.

## Kaldırma

1. Sistem tepsisindeki simgeye sağ tıklayın ve **Quit** (Çıkış) seçeneğini seçin.
2. Windows **Ayarlar** uygulamasını açın, ardından **Uygulamalar**, sonra **Yüklü uygulamalar** bölümüne gidin.
3. **Whirl** uygulamasını bulun ve **Kaldır** seçeneğini seçin.

Ayarlarınız kalır. Onları da kaldırmak için `%APPDATA%\Whirl` klasörünü silin.

## Katkıda bulunma

- Bir hata ya da Whirl'ün yapması gereken bir şey: [bir sorun bildirin](https://github.com/akshit-bansal11/whirl/issues/new/choose).
- Bir güvenlik sorunu: [SECURITY.md](../../SECURITY.md) dosyasında anlatıldığı gibi özel olarak bildirin.
- Kod: [CONTRIBUTING.md](../../CONTRIBUTING.md) dosyasını okuyun. Herkes [davranış kurallarına](../../CODE_OF_CONDUCT.md) uyar.

## Destek

Whirl ücretsizdir. İşinize yarıyorsa ve bunu maddi olarak göstermek isterseniz üç yol var:

- **[Ko-fi](https://ko-fi.com/akshit_bansal11)**, her yerden.
- **[PayPal](https://paypal.me/AkshitBansal141)**, her yerden.
- **UPI**, Hindistan'daki herhangi bir UPI uygulamasından: `artistbansal2004@okaxis`

Bir yıldız vermek, bir hata bildirmek veya başkalarına anlatmak da aynı ölçüde yardımcı olur.

## Lisans

[MIT](../../LICENSE).

## Teşekkürler

- Simgeler projenin simge kitaplığından gelir. Bazıları [Lucide](https://lucide.dev) (ISC) simgelerinden yeniden çizilmiştir; bunların bir kısmı [Feather](https://github.com/feathericons/feather) (MIT) kaynaklıdır.
- Dönüştürücü, değiştirilmemiş [FFmpeg](https://ffmpeg.org) yazılımını GNU Lesser General Public License, sürüm 2.1 veya sonrası altında kullanır. Kaynak kodu [ffmpeg-9.1.tar.xz](https://ffmpeg.org/releases/ffmpeg-9.1.tar.xz) dosyasındadır ve her sürümde kaynaklar `Whirl-<version>-media-sources.zip` içinde yer alır.
- FFmpeg; her biri kendi lisansı altında olan LAME, libopus, libvorbis, libogg, libvpx, libwebp, dav1d, zlib ve mingw-w64 çalışma zamanı ile birlikte gelir.
- Eklentiler yükleyicinin parçası değildir; onları Ayarlar'dan indirirsiniz. Bunlar yt-dlp (GPL-3.0-or-later), QuickJS-NG (MIT), Real-ESRGAN-ncnn-vulkan (MIT), Real-ESRGAN modelleri (BSD-3-Clause) ve Philip Hofmann'dan 4xHFA2k (CC BY 4.0, ncnn biçimine dönüştürülmüş) şeklindedir.
- Diğer tüm lisanslar Whirl ile birlikte kurulan `THIRD-PARTY-NOTICES.txt` dosyasındadır. Sistem tepsisi menüsündeki **Licences** (Lisanslar) öğesi bu dosyayı açar.
- Whirl, Kando ve Arc'tan esinlenmiştir. İkisiyle de ya da Microsoft ile bağlantılı değildir ve onlar tarafından desteklenmemektedir. Windows, Microsoft'un ticari markasıdır.
