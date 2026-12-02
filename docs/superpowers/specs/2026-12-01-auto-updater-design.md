# Atualização automática pelo GitHub

Data: 2026-12-01 · Status: aguardando aprovação

## Intenção

O programa vive na bandeja por semanas. Quem o instalou não volta ao GitHub para ver se saiu versão
nova. Ele mesmo passa a descobrir a versão nova e a instalar, avisando antes ou não, conforme a
escolha da pessoa.

## Objetivos

- Cinco minutos depois de abrir, e no máximo **uma consulta por dia**, o programa pergunta ao GitHub
  qual é a última release.
- Com versão nova, abre um popup: "Atualizar agora" ou "Depois".
- Uma opção **"Atualizar automaticamente"** faz tudo sem clique: baixa, confere, instala e reabre.
- **Consumo mínimo**: a bandeja não ganha thread, polling, TLS nem JSON residentes e continua dentro
  da meta de 5 MB. A consulta e o popup rodam num processo que existe só enquanto trabalha.

## Fora do escopo

- Assinatura digital do instalador (continua sem assinatura).
- Canais beta e releases `prerelease`.
- Voltar a uma versão anterior.
- Notas da release dentro do popup.
- "Pular esta versão".
- Atualizar sem o instalador, trocando só o `.exe`.

## Anti-objetivos (seria falha mesmo que funcionasse)

- A bandeja acordar fora do que já acorda hoje, ou carregar `winhttp.dll` sem precisar.
- Mais de uma consulta por dia, também com o programa reaberto várias vezes.
- Instalar sem conferir o SHA-256 do arquivo baixado.
- Um build local de desenvolvimento pedir atualização.

## Abordagens consideradas

| Abordagem | Troca |
|---|---|
| **Processo curto `--update`, disparado por timer da bandeja (escolhida)** | A bandeja só ganha um handle de timer. Rede e janela vivem 1 a 2 s por dia. Exige um terceiro modo de execução |
| Rede numa thread da bandeja | Mais simples, mas TLS e JSON ocupam a memória da bandeja o dia todo |
| Tarefa no Agendador do Windows | Zero custo na bandeja, mas não combina com "5 min depois de abrir" e o instalador teria de registrar e remover a tarefa |

HTTP: WinHTTP do Windows (crate `windows`, sem dependência nova). `reqwest` e `ureq` aumentam o
binário sem ganho. Popup: janela Slint no `--update`, que mostra progresso. `MessageBoxW` sairia mais
barato, mas não tem progresso e deixaria o download em silêncio.

## Decisões

### Quando

- A bandeja cria um *waitable timer* e o põe na lista de handles de espera que já tem. Ele dispara
  **5 min depois de abrir** e depois **a cada 24 h** (mais uma margem de 10 min, para a consulta
  nunca cair no dia seguinte por poucos segundos) enquanto o programa estiver aberto.
- Ao disparar, a bandeja abre `exe --update`, a menos que "Verificar atualizações" esteja desligado.
- O dia da última consulta fica em `%APPDATA%\mchose-v9-pro-audio-switcher\update.json`
  (`last_check` em segundos Unix). O `--update` sai sem consultar se a última consulta tem menos de
  24 h. Um relógio no futuro conta como "vencido".
- Falha de rede não consome o dia: tenta de novo 1 h depois, no máximo 3 vezes por dia e também na
  próxima abertura. Isso vale para qualquer falha: consulta, download ou conferência.
- Ligar "Verificar atualizações" na janela arma o timer; desligar o cancela. A bandeja já relê as
  configurações a cada `SETTINGS_CHANGED`.

### Consulta

- `GET https://api.github.com/repos/medeiroz/mchose-v9-pro-audio-switcher/releases/latest`, com
  `User-Agent` e `Accept: application/vnd.github+json`. O endpoint já ignora draft e prerelease.
- Usa `tag_name` (`v0.1.5`) e, no asset `MchoseAudioSwitcher-Setup-*.exe`, `browser_download_url`,
  `size` e `digest` (`sha256:…`). Medido na v0.1.2: o `digest` já vem preenchido, então o workflow de
  release não muda.
- A versão atual vem do `APP_VERSION` do build, que o `build.rs` passa a expor com
  `cargo:rustc-env`. **Sem `APP_VERSION` (build local) o atualizador não faz nada.**
- Comparação numérica `major.minor.patch`. Só versão **maior** que a atual é atualização.

### Dois botões, três comportamentos

Em `settings.json`, as duas opções do usuário (`#[serde(default)]`; o arquivo antigo continua válido):

| Opção | Padrão | Efeito |
|---|---|---|
| `check_updates` | ligada | Liga a consulta diária e o popup |
| `auto_update` | **ligada** (decisão posterior à aprovação do design) | Só vale com `check_updates` ligada; faz tudo sem perguntar |

Na janela, são duas caixas, no molde da "Iniciar com o Windows". "Atualizar automaticamente" fica
desabilitada enquanto "Verificar atualizações" está desligada.

- **Só verificar (com "Atualizar automaticamente" desligada):** com versão nova, o `--update` abre o popup. "Depois" fecha, e o aviso
  volta na consulta do dia seguinte.
- **Automático:** o `--update` **não abre janela alguma**, o que também poupa a memória do Slint.
  Baixa, confere, instala e reabre. Registra cada passo no `app.log`.
- No automático, se o asset não trouxer `digest`, o programa **não instala sozinho**: cai no popup
  com um botão que abre a página da release.

### Download e instalação

- O arquivo vai para `%TEMP%`, em nome próprio. Confere-se o tamanho e o SHA-256 (BCrypt do
  Windows, sem crate nova) contra o `digest`. Se não bater, apaga e registra o erro.
- Aceita-se só URL `https://github.com/medeiroz/mchose-v9-pro-audio-switcher/releases/download/…`.
- O instalador roda destacado do `--update`, com
  `/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /RELAUNCH=1`. Ele fecha a bandeja, a janela e o próprio
  `--update` (o `taskkill /IM` já existente).
- No `setup.iss`, uma entrada nova de `[Run]` reabre `--tray` só quando `/RELAUNCH=1` foi passado
  (`Check:`). A entrada atual, com `skipifsilent`, continua igual, e a instalação silenciosa comum
  continua deixando o app fechado, como o `installer/test.ps1` espera.
- Quem aceita o popup vê uma barra de progresso (Baixando… / Instalando…). No automático não se vê
  nada: o ícone some por alguns segundos e volta.
- Apagar o instalador de `%TEMP%` fica para a próxima consulta, já que o `--update` é encerrado pelo
  próprio instalador.

### Textos

Tudo novo entra em `Texts` (`src/i18n.rs`) em inglês e português. Uma língua sem o texto não compila.

## Restrições

- Um `.exe`, três modos de execução (`--tray`, `--window`, `--update`).
- `winhttp.dll` carregada sob demanda (*delay-load* no `build.rs`), para a bandeja não mapeá-la.
- O `--update` toma um mutex próprio, para nunca haver dois ao mesmo tempo.
- Instalação por usuário, sem administrador (como hoje).

## Riscos aceitos

- **Segurança:** o instalador não é assinado. O SHA-256 protege contra download corrompido, mas não
  contra uma conta do GitHub comprometida. Vale para qualquer atualizador sem assinatura.
- **Automático em hora ruim:** a bandeja fica fora do ar por alguns segundos, e o headset não troca
  de dispositivo nesse intervalo. O programa pergunta o estado ao receptor ao reabrir.

## Testes

- Funções puras, em `cargo test`: comparação de versões (`v0.1.10` > `v0.1.9`), leitura do JSON da
  release (com e sem `digest`, sem asset, prerelease), vencimento do dia (relógio no futuro), SHA-256
  contra vetores conhecidos.
- `Settings` antigo, sem os campos novos, carrega com os padrões.
- `installer/test.ps1`: instalação silenciosa com `/RELAUNCH=1` deixa o app rodando, e sem o
  parâmetro continua deixando-o fechado.
- Manual, uma vez: consulta real ao GitHub, popup, instalação sobre a versão anterior e medição de
  memória da bandeja antes e depois.

## A critério de quem implementa

Nomes de módulos (`src/update/…`), formato exato do `update.json`, textos, aparência do popup e a
chamada ao WinHTTP.
