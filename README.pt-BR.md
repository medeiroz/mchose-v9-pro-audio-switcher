# MCHOSE V9 PRO Audio Switcher

[English](README.md) · **Português**

Programa de bandeja para Windows que troca o alto-falante e o microfone quando o headset
**MCHOSE V9 PRO** liga ou desliga.

O receptor USB fica sempre conectado, então o Windows continua mostrando o headset como disponível
mesmo desligado. O programa ouve o receptor e troca os dispositivos padrão por você.

> Projeto independente, sem vínculo com a MCHOSE. Feito e testado somente com o **V9 PRO**
> (receptor `VID_291D&PID_385D`); outros modelos não são reconhecidos.

O programa e o instalador seguem o idioma de exibição do Windows: português quando o Windows está em
português, inglês nos demais casos.

## Instalar

1. Baixe o `MchoseAudioSwitcher-Setup-<versão>.exe` da
   [última versão](https://github.com/medeiroz/mchose-v9-pro-audio-switcher/releases/latest).
2. Execute. Não pede administrador.

O instalador não é assinado: se o Windows mostrar o aviso do SmartScreen, clique em
"Mais informações" e depois em "Executar assim mesmo".

Para atualizar à mão, instale a versão nova por cima (o programa também pode fazer isso, veja
[Atualizações](#atualizações)). Para remover, use "Aplicativos instalados" do
Windows; suas configurações ficam em `%APPDATA%\mchose-v9-pro-audio-switcher`.

## Usar

A cor do ícone na bandeja, repetida na janela, mostra o estado do headset:

| Cor | Headset |
|---|---|
| **Vermelho** | Desligado |
| **Verde** | Ligado, bateria acima de 50% ou ainda não informada |
| **Azul** | Ligado, bateria com 50% ou menos |
| **Amarelo** | Ligado, bateria com 20% ou menos |
| **Cinza** | Desconhecido: sem receptor, ou ainda sem sinal dele |

Passe o mouse sobre o ícone para ver a bateria.

| Ação | Resultado |
|---|---|
| Clique no ícone | Abre a janela |
| Clique direito | Abrir · Troca automática · Sair |

Na janela:

- **Troca automática:** liga e desliga a troca.
- **Com o headset desligado, usar:** para o alto-falante e para o microfone, "O que estava antes"
  (padrão) ou um dispositivo específico.
- **Iniciar com o Windows.** É a mesma chave dos aplicativos de inicialização do Gerenciador de
  Tarefas: desative por lá e a caixa é desmarcada; marque a caixa e ele volta a ficar habilitado lá.

A janela abre no canto inferior direito da tela. Depois que você a arrasta para outro lugar, ela abre
onde você a deixou.

Quando o headset liga, ele vira o dispositivo padrão. Quando desliga, só são trocadas as funções em
que ele era o padrão: o que você escolheu à mão continua como está.

## Atualizações

Duas caixas na janela:

- **Verificar atualizações** (ligada por padrão): cerca de 5 minutos depois de o programa abrir, e
  depois uma vez por dia, ele consulta no GitHub a versão mais recente. Se houver versão nova e a
  segunda caixa estiver desmarcada, um popup oferece "Atualizar agora" ou "Depois"; "Depois"
  pergunta de novo no dia seguinte.
- **Atualizar automaticamente** (ligada por padrão, e só disponível com a primeira marcada): sem
  popup. O programa baixa o instalador, instala em segundo plano e se reabre; o ícone da bandeja
  some por alguns segundos.

A janela também mostra a versão instalada (o menu do ícone da bandeja também), com um botão **Verificar agora** que consulta o GitHub
na hora, independentemente das duas caixas. Ele sempre responde numa janela: a oferta, "você já tem
a versão mais recente" ou o motivo da falha. Nunca instala sozinho. Um build feito localmente não
tem número de versão para comparar, então mostra "(dev)" e fica sem o botão.

Nos dois casos, o instalador baixado é conferido contra o hash SHA-256 que o GitHub publica junto
com a versão, e não é executado se os dois forem diferentes. Uma versão sem esse hash nunca é
instalada sozinha: o popup oferece a página de download.

Como na instalação manual, o instalador não é assinado. Uma consulta que falha (sem rede, por
exemplo) é repetida uma hora depois, até três tentativas por dia.

## Consumo

O processo da bandeja usa cerca de 2 MB de memória privada e nada de processador enquanto parado:
ele dorme até o receptor, o Windows ou você fazerem algo. A janela é um segundo processo, que só
existe enquanto está aberta.

## Como funciona

O programa lê o canal HID `MI_00&COL05` do receptor (relatórios de 64 bytes):

| Início do relatório | Significado |
|---|---|
| `55-11-01` | headset ligou |
| `55-65-<bateria>-<situação>` | ligado, com a bateria em porcentagem |
| `55-65-00` ou situação `1A` | desligado |

Os relatórios chegam só quando algo muda. Para saber o estado ao conectar, o programa envia a mesma
consulta de bateria do aplicativo do fabricante (`55-65-01`); três consultas sem resposta significam
headset desligado. Ela é repetida quando o PC volta da suspensão e quando você abre a janela ou passa o
mouse no ícone. Nada mais é escrito no receptor.

A troca do dispositivo padrão usa a interface `IPolicyConfig` do Windows, que não é documentada.

Arquivos em `%APPDATA%\mchose-v9-pro-audio-switcher`: `settings.json` (escolhas), `memory.json`
(dispositivos usados antes), `status.json` (estado atual), `window.json` (onde você deixou a
janela), `update.json` (quando as atualizações foram verificadas) e `app.log` (sinais, trocas e
atualizações).

## Compilar

Requer Rust no Windows.

```powershell
cargo test
cargo build --release
./installer/build.ps1            # instalador; requer Inno Setup 6
```

Testes que precisam do receptor conectado:

```powershell
cargo test -- --ignored reader_learns_the_state lists_headset
```

Com o compilador GNU (`x86_64-pc-windows-gnu`), se o Rust não encontrar as ferramentas do MinGW,
aponte-as em `.cargo/config.toml` (arquivo local, fora do Git):

```toml
[target.x86_64-pc-windows-gnu]
rustflags = ["-Cdlltool=C:/caminho/mingw64/bin/dlltool.exe"]

[env]
WINDRES = "C:/caminho/mingw64/bin/windres.exe"
AR = "C:/caminho/mingw64/bin/ar.exe"
```

Sem o `windres`, o `.exe` local sai sem ícone e sem versão.

O desenho do ícone está em `src/icon.rs`; depois de mudá-lo, rode
`cargo test write_app_icon -- --ignored` para atualizar `assets/app.ico`.

Diagnóstico do receptor (ligue e desligue o headset durante os 60 segundos):

```powershell
pwsh -NoProfile -File .\escutar-receptor.ps1 -Seconds 60
```

## Publicar uma versão

Cada push na `main` que mude algo além de documentação gera a release `v<maior.menor>.<número>`,
com `maior.menor` vindo do `Cargo.toml` e o número crescendo sozinho. Para passar de 0.1 para 0.2,
altere a versão no `Cargo.toml`. Não é preciso criar tags à mão.

## Licença

[MIT](LICENSE). A janela usa a biblioteca [Slint](https://slint.dev):

[![Made with Slint](https://raw.githubusercontent.com/slint-ui/slint/master/logo/MadeWithSlint-logo-whitebg.png)](https://slint.dev)
