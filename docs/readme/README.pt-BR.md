<!-- source: sha256:c39565116053 -->
<h1 align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="../../assets/brand/whirl/whirl-wordmark-dark.svg"><img src="../../assets/brand/whirl/whirl-wordmark-light.svg" width="300" alt="Whirl"></picture></h1>

<p align="center">Um menu circular para Windows, macOS e Linux que abre no ponteiro do mouse: abra aplicativos, execute comandos, aja sobre o texto selecionado e converta arquivos.</p>

<p align="center">
<a href="https://github.com/akshit-bansal11/whirl/actions/workflows/ci.yml"><img src="https://github.com/akshit-bansal11/whirl/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
<a href="https://github.com/akshit-bansal11/whirl/releases/latest"><img src="https://img.shields.io/github/v/release/akshit-bansal11/whirl" alt="Última versão"></a>
<a href="https://github.com/akshit-bansal11/whirl/releases"><img src="https://img.shields.io/github/downloads/akshit-bansal11/whirl/total" alt="Total de downloads"></a>
<a href="../../LICENSE"><img src="https://img.shields.io/github/license/akshit-bansal11/whirl" alt="Licença"></a>
<img src="https://img.shields.io/badge/platform-Windows%20%7C%20macOS%20%7C%20Linux-informational" alt="Plataformas: Windows, macOS, Linux">
<a href="https://akshit-bansal11.github.io/whirl/"><img src="https://img.shields.io/badge/website-akshit--bansal11.github.io%2Fwhirl-black" alt="Site"></a>
</p>

<!-- languages:start -->
<p align="center"><a href="../../README.md">English</a> · <a href="README.ar.md">العربية</a> · <a href="README.de.md">Deutsch</a> · <a href="README.es.md">Español</a> · <a href="README.fr.md">Français</a> · <a href="README.hi.md">हिन्दी</a> · <a href="README.it.md">Italiano</a> · <a href="README.ja.md">日本語</a> · <a href="README.ko.md">한국어</a> · <a href="README.nl.md">Nederlands</a> · <a href="README.pl.md">Polski</a> · <a href="README.pt-BR.md">Português (Brasil)</a> · <a href="README.ru.md">Русский</a> · <a href="README.tr.md">Türkçe</a> · <a href="README.zh-CN.md">简体中文</a></p>
<p align="center">Traduzido com ajuda de IA. O <a href="../../README.md">README em inglês</a> é o mais recente.</p>
<!-- languages:end -->

<p align="center"><img src="../../assets/wheel-full.png" width="520" alt="A roda do Whirl: de 1 a 10 itens que preenchem o círculo, para aplicativos, pastas, comandos e mais."></p>

## Por que o Whirl

O que você usa muito fica a uma tecla e um movimento, onde quer que o ponteiro esteja. Segure **Alt+Q** (**Option+Q** no Mac), aponte e solte. Arquivos que você está arrastando podem virar outro formato na mesma roda, no seu próprio computador.

## Recursos

- Abra aplicativos, arquivos, pastas e sites, execute comandos e pressione atalhos.
- Uma roda tem de 1 a 10 itens, que preenchem o círculo. Um item pode abrir até 10, e cada um deles até 5 em um terceiro nível.
- Os dígitos de 1 a 9 e 0 escolhem as dez posições.
- Conversor embutido: arraste arquivos sobre um formato.
- Uma roda diferente para o texto selecionado e uma para cada aplicativo que você escolher.
- Ícones em três espessuras de linha, seus próprios ícones e os dos seus sites; no Windows e no macOS, também os dos seus aplicativos.
- Uma janela de configurações em que a própria roda é o editor, e o grupo **Look** (aparência) para fonte, tamanhos e espessura dos ícones.

<details>
<summary><b>Mais sobre os recursos</b></summary>

- Use com o mouse ou o teclado. Digite para buscar.
- Até 8 rodas do dia a dia, que você alterna com Page Up e Page Down, e até 32 rodas para aplicativos específicos. No Windows vem uma roda para o VS Code.
- Ações difíceis de desfazer, como Restart (reiniciar), só rodam enquanto você as segura.
- Seus ícones podem vir de um arquivo SVG, de código SVG colado ou de uma imagem.
- Escrito em Rust. Ele desenha a própria roda, então não há motor web por dentro.

</details>

<p align="center"><img src="../../assets/editor.png" width="720" alt="A janela de configurações no Windows: a própria roda é o editor."></p>

<p align="center"><img src="../../assets/look.png" width="390" alt="O grupo Look no Windows: prévia da roda com fonte, tamanho da fonte, da roda e dos ícones e espessura."> <img src="../../assets/converter.png" width="390" alt="A roda do conversor para uma imagem JPG, com os formatos possíveis."></p>

Medido nas máquinas Windows do GitHub no commit `4739d12`: instalador de 8.5 MB (8,468,848 bytes), 30.3 MB instalado (30,301,409 bytes), 5.1 MB de memória privada em repouso, e a roda abre em 17.6 ms (mediana de 11 aberturas; a primeira após iniciar levou 85.5 ms). No seu PC será diferente. Não há esses números para macOS e Linux.

## Instalação

As versões para macOS e Linux foram verificadas apenas por testes automáticos, não por pessoas em máquinas reais. Os três sistemas têm a mesma janela de configurações, em que a própria roda é o editor.

### Windows

O Whirl precisa do Windows 10, versão 1607 ou posterior, ou do Windows 11, de 64 bits.

1. Baixe `Whirl-<version>-x64-setup.exe` na [página de versões](https://github.com/akshit-bansal11/whirl/releases/latest).
2. Execute o arquivo. O instalador não tem assinatura de código, então o Windows pode mostrar **O Windows protegeu o computador**. Isso significa que o Windows não conhece o fornecedor. Se você confia no arquivo, escolha **Mais informações** e depois **Executar assim mesmo**.

Ele instala apenas para o seu usuário e não pede permissão de administrador. Depois, o Whirl fica na bandeja do sistema, perto do relógio. Clique no ícone dele para abrir a roda ou clique com o botão direito para abrir o menu. Se uma versão mais antiga do Whirl estiver em execução, feche-a por esse menu antes de instalar.

Para conferir o arquivo antes, compare a impressão digital dele com a linha em `SHA256SUMS` da mesma versão:

```powershell
Get-FileHash .\Whirl-<version>-x64-setup.exe -Algorithm SHA256
```

Com a [CLI do GitHub](https://cli.github.com), você também pode verificar se o arquivo foi compilado por este repositório:

```powershell
gh attestation verify .\Whirl-<version>-x64-setup.exe --repo akshit-bansal11/whirl
```

### macOS

O Whirl precisa do macOS 11 ou mais recente, em Apple silicon ou Intel. Baixe `Whirl-<version>-macos-universal.dmg` da [página de versões](https://github.com/akshit-bansal11/whirl/releases/latest) e arraste **Whirl** para **Aplicativos**.

O Whirl não é notarizado pela Apple, então o macOS não o abre de imediato. Se você confia no arquivo:

1. Tente abrir o Whirl e feche o aviso. Não mova o Whirl para o Lixo.
2. Abra **Ajustes do Sistema** e depois **Privacidade e Segurança**.
3. Role para baixo, clique em **Abrir Mesmo Assim** e depois em **Abrir**.

Mais em [Instalar o Whirl no macOS](../INSTALL-MACOS.md).

### Linux

Há arquivos `.deb`, `.rpm` e `.tar.gz` para x64 e arm64. O Whirl roda no X11 e no Wayland com KDE Plasma, GNOME ou sway, onde algumas ações ainda não funcionam. Veja [Instalar o Whirl no Linux](../INSTALL-LINUX.md).

## Início rápido

1. Segure **Alt+Q**. A roda abre no ponteiro.
2. Aponte para um item, use as setas ou pressione o número dele (1 a 9, e 0 para o décimo).
3. Solte para escolher. Um clique ou **Enter** também serve. Um item com submenu abre um segundo anel.
4. Solte no centro, ou pressione **Escape**, para fechar a roda.
5. Selecione algum texto e segure **Alt+Q** novamente. Você ganha uma roda para esse texto.

Esse é o modo **Quick**. No modo **Manual**, escolhido em **How to pick** nas Configurações, você pressiona **Alt+Q** uma vez e depois clica.

Todas as teclas estão no [guia do usuário](../USER-GUIDE.md#keys).

## Arrastar para converter

1. Comece a arrastar um ou mais arquivos no seu gerenciador de arquivos. Mantenha o botão do mouse pressionado.
2. Pressione **Alt+Q**. A roda mostra em que esses arquivos podem ser convertidos.
3. Solte o botão do mouse e escolha um formato. No Mac, e no Linux com Wayland, mova um pouco o ponteiro antes, para a roda ver os arquivos.

Os novos arquivos são salvos ao lado dos originais. Os originais não são alterados e nada é sobrescrito. Funciona com imagens, PDF, vídeo, áudio, legendas, documentos, planilhas, dados, arquivos compactados, e-books, fontes, modelos 3D, mapas, contatos e desenhos. A [lista completa de formatos](../USER-GUIDE.md#what-it-converts) e os limites estão no guia do usuário.

## Ampliar imagens

No Windows, no macOS e no Linux x64. Deixe uma imagem 2, 4, 8 ou 16 vezes mais larga e alta com um modelo de IA que roda no seu PC. Baixe um modelo nas configurações, página **Add-ons** (complementos), e escolha **Upscale** (ampliar) na página **Edit** (editar) da roda do conversor. É preciso uma placa de vídeo com Vulkan, e o resultado tem no máximo 268 megapixels.

## Baixar de um link

Arraste um link e pressione **Alt+Q**: a roda o recebe. Salve o vídeo como MP4, WEBM ou MKV, nas qualidades que o link tiver, ou só o som como MP3, M4A ou Opus, ou as legendas. Isso usa o yt-dlp, que você baixa nas configurações, página **Add-ons**. Baixe apenas o que você tem direito de baixar; muitos sites proíbem isso nos termos.

## Configurações

Abra o menu do ícone da bandeja (o da barra de menus no Mac) e escolha **Settings** (configurações). Você arrasta um bloco, como App, Website ou Submenu, para a roda, ou pressiona **Add item** (adicionar item), arrasta itens para movê-los e solta um em **Bin** (lixeira) para removê-lo. Arquivos, programas e links também podem ser soltos na roda. Em **Look**, na página **General**, você define fonte, tamanho da fonte, da roda e dos ícones e a espessura. Também pode mudar o atalho, ativar **Start with Windows** (iniciar com o Windows; no macOS e no Linux, **Start at login**) e definir como os arquivos convertidos são salvos. As mudanças são salvas sozinhas, e **Undo** (desfazer) reverte mudanças nas rodas uma por vez.

No Windows, na primeira execução, aplicativos na roda com o ícone padrão ou um círculo simples ganham o próprio ícone. Um ícone escolhido por você nunca é substituído.

## Documentação

- [Guia do usuário](../USER-GUIDE.md): tudo o que você pode fazer.
- [Arquitetura](../ARCHITECTURE.md): como o Whirl é construído.
- [Desenvolvimento](../DEVELOPING.md): compilar, testar e publicar versões.
- [Registro de alterações](../../CHANGELOG.md): o que cada versão traz.

## Segurança e privacidade

- Sem conta e sem rastreamento. O Whirl não se atualiza sozinho; as ferramentas de download têm um botão **Update** (Atualizar).
- Seus arquivos são convertidos no seu computador. Eles não são enviados.
- O Whirl só acessa a internet por conta própria para uma coisa: o ícone de um site que você colocou na roda, pedido a esse site. Você pode desligar isso nas configurações.
- Um complemento só é obtido quando você pressiona **Download** (Baixar) ou **Update**. Um link só é consultado depois que a roda o pega.
- **Search** (Pesquisar) no texto selecionado abre o navegador no Google com esse texto.
- `config.json` contém comandos que são executados quando você os escolhe. Não use um arquivo de alguém em quem você não confia.

Detalhes e como relatar um problema estão em [SECURITY.md](../../SECURITY.md).

## Desinstalação

Para macOS e Linux, veja as páginas de instalação acima. No Windows:

1. Clique com o botão direito no ícone da bandeja e escolha **Quit** (Sair).
2. Abra **Configurações** do Windows, depois **Aplicativos** e **Aplicativos instalados**.
3. Encontre o **Whirl** e escolha **Desinstalar**.

Suas configurações continuam salvas. Para removê-las também, exclua a pasta `%APPDATA%\Whirl`.

## Como contribuir

- Um erro ou algo que o Whirl deveria fazer: [abra uma issue](https://github.com/akshit-bansal11/whirl/issues/new/choose).
- Um problema de segurança: relate em privado, como diz [SECURITY.md](../../SECURITY.md).
- Código: leia [CONTRIBUTING.md](../../CONTRIBUTING.md). Todo mundo segue o [código de conduta](../../CODE_OF_CONDUCT.md).

## Apoio

O Whirl é gratuito. Se ele for útil para você e você quiser agradecer com dinheiro, há três formas:

- **[Ko-fi](https://ko-fi.com/akshit_bansal11)**, de qualquer lugar.
- **[PayPal](https://paypal.me/AkshitBansal141)**, de qualquer lugar.
- **UPI**, de qualquer aplicativo UPI na Índia: `artistbansal2004@okaxis`

Uma estrela, um relato de erro ou recomendar a alguém ajuda tanto quanto.

## Licença

[MIT](../../LICENSE).

## Créditos

- Os ícones vêm da biblioteca de ícones do próprio projeto, sob a licença MIT.
- O texto do site usa [Geist e Geist Mono](https://github.com/vercel/geist-font), sob a SIL Open Font License 1.1 ([texto](../../site/fonts/LICENSE-Geist.txt)).
- O conversor usa [FFmpeg](https://ffmpeg.org), sem modificações, sob a GNU Lesser General Public License, versão 2.1 ou posterior. O código-fonte é [ffmpeg-9.1.tar.xz](https://ffmpeg.org/releases/ffmpeg-9.1.tar.xz), e cada versão traz o código-fonte em `Whirl-<version>-media-sources.zip`.
- O FFmpeg vem com outras bibliotecas, cada uma com sua própria licença.
- Os complementos não fazem parte do instalador; você os baixa nas Configurações. Eles são yt-dlp (GPL-3.0-or-later), QuickJS-NG (MIT), Real-ESRGAN-ncnn-vulkan (MIT), os modelos Real-ESRGAN (BSD-3-Clause) e 4xHFA2k de Philip Hofmann (CC BY 4.0, convertido para ncnn).
- No Linux, o vídeo H.264 é criado com a biblioteca OpenH264 da Cisco, um complemento que você baixa na página **Add-ons**. OpenH264 Video Codec provided by Cisco Systems, Inc. Ela está sob a licença BSD, com a licença de patente H.264 da Cisco para uso pessoal e não remunerado.
- Todas as outras licenças estão em `THIRD-PARTY-NOTICES.txt`, que é instalado com o Whirl. O item **Licences** (Licenças) do menu da bandeja abre esse arquivo.
- O Whirl é inspirado no Kando e no Arc. Não é afiliado nem endossado por eles, pela Microsoft ou pela Apple. Windows é marca da Microsoft, macOS da Apple e Linux de Linus Torvalds.
