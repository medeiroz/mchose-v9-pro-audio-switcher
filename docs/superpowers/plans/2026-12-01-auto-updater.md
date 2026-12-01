# Atualização automática Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Cinco minutos depois de abrir, e no máximo uma vez por dia, o programa consulta a última release no GitHub e mostra um popup (ou, com "Atualizar automaticamente", baixa, confere e instala sem clique).

**Architecture:** A bandeja ganha só um *waitable timer* e, quando ele dispara, abre `exe --update`. Esse processo curto consulta, mostra o popup ou instala, e some. Toda a lógica de decisão é função pura testada; WinHTTP, BCrypt e o timer ficam em `src/win/`.

**Tech Stack:** Rust, crate `windows` (WinHTTP, BCrypt, timers), Slint (só no popup), `serde_json`, Inno Setup.

**Spec:** `docs/superpowers/specs/2026-12-01-auto-updater-design.md`

## Global Constraints

- Sem dependência nova no `Cargo.toml`: só features novas da crate `windows` (`Win32_Networking_WinHttp`, `Win32_Security_Cryptography`).
- A bandeja continua dentro de 5 MB de memória privada e não ganha thread, polling nem acordada fora do timer.
- No máximo **uma consulta por dia** (86 400 s); falhas tentam de novo 1 h depois, no máximo 3 por dia.
- Primeira consulta 5 min depois de abrir; depois a cada 24 h.
- Só versão **maior** que a atual é atualização; comparação numérica `major.minor.patch`.
- Build sem `APP_VERSION` (local) nunca verifica.
- Nunca instalar sem conferir tamanho e SHA-256 do `digest` do GitHub.
- URL aceita só `https://github.com/medeiroz/mchose-v9-pro-audio-switcher/releases/download/<tag>/MchoseAudioSwitcher-Setup-<versão>.exe`.
- Instalador chamado com `/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /RELAUNCH=1`, destacado do `--update`.
- Textos novos em `Texts` (`src/i18n.rs`), inglês e português.
- Comentários em inglês, como o resto do código. Cada tarefa fecha com `cargo test --locked` e `cargo clippy --locked --all-targets -- -D warnings` verdes (é o que o CI roda).
- Passos de **commit**: só rodar quando o usuário tiver pedido commits. Passos marcados **[precisa de OK]** abrem janela ou instalam no PC: pedir antes (o usuário pode estar jogando).

## Review Focus

- GitHub devolve erro (`{"message":"API rate limit exceeded"}`), 403/5xx ou a rede cai: nada de popup nem pânico; conta como falha e tenta de novo conforme as regras.
- Release com tag fora de `X.Y.Z` (`nightly`, `v1.2`), `prerelease`, `draft`, sem o asset do instalador ou com URL de outro dono: ignorada, nunca instalada.
- Download truncado, página de erro HTML no lugar do `.exe` ou hash diferente: o arquivo é apagado e **não é executado**.
- Relógio do PC voltando ou saltando: não consultar mais de uma vez por dia nem travar para sempre.
- Dois `--update` ao mesmo tempo, ou `check_updates` desligada durante uma consulta: um só roda; desligada não consulta.

---

### Task 1: Opções do usuário e versão do build

**Files:**
- Modify: `src/model.rs` (`Settings`, `Default`, teste `settings_saved_by_the_previous_version_load_unchanged`)
- Modify: `build.rs`

**Interfaces:**
- Produces: `Settings.check_updates: bool` (padrão `true`) e `Settings.auto_update: bool` (padrão `false`); `APP_VERSION` visível ao compilador via `option_env!("APP_VERSION")` só em build de release.

- [ ] **Step 1: Write the failing test** em `src/model.rs`: `old_settings_get_the_update_defaults` carrega o JSON do teste existente (sem os campos novos) e afirma `check_updates == true` e `auto_update == false`. Ajuste o teste existente para listar os dois campos novos com esses valores.
- [ ] **Step 2: Run** `cargo test --locked model::` — Expected: erro de compilação (campos não existem).
- [ ] **Step 3: Add** os dois campos a `Settings` e a `Default` (`#[serde(default)]` do struct já cobre arquivos antigos). Em `build.rs`, dentro de `windows_resource()` e antes do `return` de não-Windows, quando `release` é `Some`, imprimir `cargo:rustc-env=APP_VERSION=<version>`. Mover a leitura de `release` para antes do `return`.
- [ ] **Step 4: Run** `cargo test --locked` — Expected: PASS.
- [ ] **Step 5: Commit** `feat: settings for update checks`

### Task 2: Versão e release do GitHub (lógica pura)

**Files:**
- Create: `src/update/mod.rs` (só `pub mod release;` por enquanto), `src/update/release.rs`
- Modify: `src/main.rs` (`mod update;`)

**Interfaces:**
- Produces:
  - `pub struct Version(pub u32, pub u32, pub u32)` (`Copy, Eq, Ord`, `Display` como `0.1.5`) com `pub fn parse(text: &str) -> Option<Version>` (aceita `v` inicial; exige três partes numéricas).
  - `pub fn current() -> Option<Version>` (de `option_env!("APP_VERSION")`).
  - `pub struct Release { pub version: Version, pub url: String, pub size: u64, pub sha256: Option<[u8; 32]> }`.
  - `pub fn parse_release(json: &[u8]) -> anyhow::Result<Option<Release>>`: `Err` se o JSON for inválido ou não tiver `tag_name` (corpo de erro da API); `Ok(None)` para draft, prerelease, tag fora de `X.Y.Z`, sem asset `MchoseAudioSwitcher-Setup-<versão>.exe` ou com `browser_download_url` diferente de `DOWNLOAD_PREFIX + tag + "/" + nome`.
  - `pub const RELEASE_API: &str`, `pub const DOWNLOAD_PREFIX: &str`.

- [ ] **Step 1: Write the failing tests** com um JSON de release como constante (copie a forma real: `gh api repos/medeiroz/mchose-v9-pro-audio-switcher/releases/latest`): `versions_compare_numerically` (`0.1.10 > 0.1.9`, `parse("v0.1.5")`, `parse("1.2")` e `parse("nightly")` são `None`), `a_normal_release_is_parsed` (versão, URL, `size`, `sha256` de 32 bytes), `a_digest_that_is_missing_or_malformed_gives_none` (release continua válida, `sha256: None`), `draft_prerelease_foreign_url_or_missing_asset_are_ignored` (`Ok(None)` em cada), `an_api_error_body_is_an_error`, `current_follows_the_build_env` (`current().map(|v| v.to_string()).as_deref() == option_env!("APP_VERSION")`).
- [ ] **Step 2: Run** `cargo test --locked update::release` — Expected: FAIL (módulo vazio).
- [ ] **Step 3: Implement** o que está em Interfaces, em `src/update/release.rs`, com `serde_json::Value`/structs `Deserialize` e `#[serde(default)]`.
- [ ] **Step 4: Run** `cargo test --locked` — Expected: PASS (também com `$env:APP_VERSION='9.9.9'; cargo test --locked update::release`, para o último teste).
- [ ] **Step 5: Commit** `feat: parse GitHub releases`

### Task 3: Calendário das consultas (lógica pura)

**Files:**
- Create: `src/update/schedule.rs`; Modify: `src/update/mod.rs` (`pub mod schedule;`), `src/store.rs` (`pub const UPDATE: &str = "update.json";`)

**Interfaces:**
- Produces: `pub const DAY: u64 = 86_400;` `pub const MAX_FAILURES: u8 = 3;` `pub fn unix_now() -> u64`; `pub struct State { pub last_check: u64, pub failures: u8, pub failures_day: u64 }` (`Default, Serialize, Deserialize, Debug, PartialEq`, `#[serde(default)]`) com `pub fn due(&self, now: u64) -> bool`, `pub fn checked(&mut self, now: u64)`, `pub fn failed(&mut self, now: u64) -> bool` (conta uma falha no dia `now / DAY`, zerando se o dia mudou; devolve `true` se ainda cabe nova tentativa).

- [ ] **Step 1: Write the failing tests**: `never_checked_is_due`; `due_only_after_a_full_day` (`last_check = t`: `due(t + DAY - 1)` falso, `due(t + DAY)` verdadeiro); `a_clock_set_back_is_due` (`now < last_check`); `three_failures_in_a_day_stop_the_retries` (as duas primeiras devolvem `true`, a terceira `false`, e `due` fica falso naquele dia mas volta no dia seguinte); `checking_clears_the_failures`; `a_corrupt_or_empty_file_loads_the_default` (via `Store::load::<State>`).
- [ ] **Step 2: Run** `cargo test --locked update::schedule` — Expected: FAIL.
- [ ] **Step 3: Implement** em `src/update/schedule.rs` (`unix_now` usa `SystemTime::now().duration_since(UNIX_EPOCH)`).
- [ ] **Step 4: Run** `cargo test --locked` — Expected: PASS.
- [ ] **Step 5: Commit** `feat: daily schedule for update checks`

### Task 4: Timer de espera

**Files:**
- Create: `src/win/timer.rs`; Modify: `src/win/mod.rs` (`pub mod timer;`)

**Interfaces:**
- Produces: `pub struct WaitableTimer` com `pub fn new() -> Result<WaitableTimer>` (auto-reset, anônimo), `pub fn arm(&self, after: Duration) -> Result<()>` (um disparo; rearmar substitui o anterior), `pub fn cancel(&self)`, `pub fn raw(&self) -> HANDLE`, `pub fn wait_ms(&self, ms: u32) -> bool`. Fecha o handle no `Drop`; `Send + Sync` como `Event`.

- [ ] **Step 1: Write the failing tests**: `it_fires_once_after_the_delay` (`arm(30 ms)`: `wait_ms(1000)` verdadeiro, e depois `wait_ms(0)` falso), `cancel_prevents_the_firing`, `arming_again_replaces_the_first_delay` (`arm(10 s)` e depois `arm(30 ms)` dispara em menos de 1 s).
- [ ] **Step 2: Run** `cargo test --locked win::timer` — Expected: FAIL.
- [ ] **Step 3: Implement** com `CreateWaitableTimerW`/`SetWaitableTimer` (tempo relativo = valor negativo em 100 ns) /`CancelWaitableTimer`, seguindo o estilo de `src/win/events.rs`.
- [ ] **Step 4: Run** `cargo test --locked` — Expected: PASS.
- [ ] **Step 5: Commit** `feat: waitable timer`

### Task 5: SHA-256 pelo Windows

**Files:**
- Create: `src/win/hash.rs`; Modify: `src/win/mod.rs`, `Cargo.toml` (feature `Win32_Security_Cryptography`)

**Interfaces:**
- Produces: `pub fn sha256_file(path: &Path) -> Result<[u8; 32]>` (lê em blocos de 64 KiB; BCrypt: `BCryptOpenAlgorithmProvider` "SHA256", `BCryptCreateHash`, `BCryptHashData`, `BCryptFinishHash`).

- [ ] **Step 1: Write the failing tests**: `known_vectors` (arquivo com `abc` → `ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad`; arquivo vazio → `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855`; um milhão de `a` → `cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0`), `a_missing_file_is_an_error`. Use um `TempDir` como o de `src/store.rs` (copie o auxiliar para um módulo de teste compartilhado só se for usado em mais de dois lugares; senão, duplique).
- [ ] **Step 2: Run** `cargo test --locked win::hash` — Expected: FAIL.
- [ ] **Step 3: Implement** `sha256_file`.
- [ ] **Step 4: Run** `cargo test --locked` — Expected: PASS.
- [ ] **Step 5: Commit** `feat: sha-256 with Windows CNG`

### Task 6: HTTP pelo WinHTTP

**Files:**
- Create: `src/win/http.rs`; Modify: `src/win/mod.rs`, `Cargo.toml` (feature `Win32_Networking_WinHttp`)

**Interfaces:**
- Consumes: `release::{RELEASE_API, parse_release}` (só no teste de rede).
- Produces:
  - `fn split_url(url: &str) -> Option<(&str /*host*/, &str /*path e query*/)>`: só `https://`, sem porta nem usuário.
  - `pub fn get(url: &str, max_bytes: usize) -> Result<Vec<u8>>`.
  - `pub fn download(url: &str, dest: &Path, progress: &mut dyn FnMut(u64, u64)) -> Result<()>` (`progress(feito, total)`, total 0 se desconhecido; grava em `dest`, apaga o arquivo parcial se falhar).
  - Ambas: `User-Agent: mchose-v9-pro-audio-switcher/<versão ou dev>`, `Accept: application/vnd.github+json` só no `get`, status diferente de 200 vira `Err("HTTP <código>")`, tempos limite de 10 s para resolver/conectar e 30 s para enviar/receber, redirecionamento no padrão do WinHTTP (não desce de https para http), resposta maior que `max_bytes` é erro.

- [ ] **Step 1: Write the failing tests**: `only_plain_https_urls_are_split` (aceita `https://api.github.com/repos/x`; recusa `http://…`, `ftp://…`, `https://host:8080/…`, `https://u@host/…`, texto sem caminho), e `#[ignore = "needs network"] fn the_real_release_api_answers` (`get(RELEASE_API, 1 << 20)` e `parse_release` dão `Ok(Some(_))`).
- [ ] **Step 2: Run** `cargo test --locked win::http` — Expected: FAIL.
- [ ] **Step 3: Implement** com `WinHttpOpen`, `WinHttpConnect`, `WinHttpOpenRequest` (`WINHTTP_FLAG_SECURE`), `WinHttpSetTimeouts`, `WinHttpSendRequest`, `WinHttpReceiveResponse`, `WinHttpQueryHeaders` (status e `Content-Length`), `WinHttpReadData` em blocos de 64 KiB; um tipo `Handle` com `Drop` chamando `WinHttpCloseHandle`.
- [ ] **Step 4: Run** `cargo test --locked` e depois `cargo test --locked the_real_release_api_answers -- --ignored` — Expected: PASS.
- [ ] **Step 5: Commit** `feat: WinHTTP get and download`

### Task 7: Baixar, conferir e rodar o instalador

**Files:**
- Create: `src/update/install.rs`; Modify: `src/update/mod.rs`

**Interfaces:**
- Consumes: `Release`, `Version`, `http::download`, `hash::sha256_file`.
- Produces:
  - `pub fn installer_path(version: Version) -> PathBuf` (`%TEMP%\MchoseAudioSwitcher-Setup-<versão>.exe`).
  - `pub const INSTALLER_ARGS: [&str; 4] = ["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/RELAUNCH=1"];`
  - `pub fn verify(path: &Path, release: &Release) -> Result<()>`: `Err` se o tamanho diferir, se `release.sha256` for `None` ou se o hash diferir.
  - `pub fn clean_leftovers(dir: &Path)`: apaga `MchoseAudioSwitcher-Setup-*.exe` da pasta.
  - `pub fn install(release: &Release, progress: &mut dyn FnMut(u64, u64)) -> Result<()>`: baixa, `verify` (apaga o arquivo e devolve o erro se falhar), roda o instalador destacado (`CommandExt::creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP)`), sem esperar.

- [ ] **Step 1: Write the failing tests**: `verify_accepts_the_matching_file`, `verify_rejects_a_wrong_size_a_wrong_hash_and_a_missing_hash` (uma asserção por caso; o erro para hash ausente menciona o motivo), `an_html_error_page_is_rejected` (arquivo com `<html>…` e `Release` real → `Err`), `clean_leftovers_removes_only_installers` (cria dois instaladores e um `outro.txt`; só este sobra), `installer_args_are_the_ones_the_spec_fixes`.
- [ ] **Step 2: Run** `cargo test --locked update::install` — Expected: FAIL.
- [ ] **Step 3: Implement** o que está em Interfaces.
- [ ] **Step 4: Run** `cargo test --locked` — Expected: PASS.
- [ ] **Step 5: Commit** `feat: download, verify and run the installer`

### Task 8: Textos, popup e caixas na janela

**Files:**
- Modify: `src/i18n.rs`, `ui/app.slint`, `src/window.rs`
- Create: `src/update/popup.rs`; Modify: `src/update/mod.rs`

**Interfaces:**
- Produces:
  - Em `Texts` (EN e PT): `check_updates`, `auto_update` (rótulos das caixas), `update_available: fn(&str /*nova*/, &str /*atual*/) -> String`, `update_now`, `update_later`, `update_downloading`, `update_installing`, `update_open_page`, `update_no_checksum` (aviso quando o GitHub não traz o hash), e as linhas de log que as tarefas seguintes precisarem (`updates_checking`, `update_found: fn(&str) -> String`, `update_failed`, `update_installed_silently`).
  - `ui/app.slint`: `export component UpdateWindow inherits Window` (título `"MCHOSE V9 PRO"`) com `in property <string> message`, `in property <string> note`, `in property <string> phase`, `in property <float> progress` (negativo = esconde a barra), `in property <bool> busy`, `in property <string> label-now/label-later/label-open`, callbacks `now()`, `later()`, `open-page()`. `MainWindow` ganha `in-out property <bool> check-updates`, `in-out property <bool> auto-update`, rótulos e callbacks `check-updates-toggled(bool)`, `auto-update-toggled(bool)`; a caixa automática fica `enabled: root.check-updates`.
  - `src/window.rs`: ligar as duas caixas a `edit(...)` como a de "Troca automática" e preenchê-las em `refresh`.
  - `pub fn show(release: &Release, current: Version, install: impl FnOnce(&mut dyn FnMut(u64, u64)) -> Result<()> + 'static) -> Result<()>` em `popup.rs`: mostra o popup; "Depois" fecha; "Atualizar agora" roda `install` numa thread com a barra de progresso e mostra "Instalando…"; sem `sha256` mostra `update_no_checksum` e só o botão que abre `https://github.com/medeiroz/mchose-v9-pro-audio-switcher/releases/latest` (`ShellExecuteW`, feature `Win32_UI_Shell` se faltar).

- [ ] **Step 1: Write the failing test** em `src/i18n.rs`: `update_texts_are_filled_in_both_languages` (strings não vazias; `update_available("0.1.5", "0.1.2")` contém as duas versões em EN e PT). A interface Slint não tem teste automático; é conferida no Step 5.
- [ ] **Step 2: Run** `cargo test --locked i18n` — Expected: FAIL (campos não existem).
- [ ] **Step 3: Implement** textos, Slint, caixas e `popup::show`. Nada de lógica de decisão aqui.
- [ ] **Step 4: Run** `cargo test --locked` e `cargo build --locked` — Expected: PASS e compila.
- [ ] **Step 5: Verificação visual [precisa de OK]:** abrir a janela e conferir as duas caixas (a segunda desabilita com a primeira desligada). O popup só é conferido na Task 9.
- [ ] **Step 6: Commit** `feat: update texts, popup and settings boxes`

### Task 9: O processo `--update`

**Files:**
- Modify: `src/update/mod.rs`, `src/win/events.rs` (`pub const UPDATE_MUTEX: &str = r"Local\MchoseAudioSwitcher.Update";`), `src/main.rs` (`Some("--update") => update::run()`; o código de saída da função vira o do processo)

**Interfaces:**
- Consumes: Tasks 1 a 8.
- Produces:
  - `pub const EXIT_RETRY: i32 = 2;`
  - `pub fn should_check(settings: &Settings, state: &State, current: Option<Version>, now: u64) -> bool` (falso sem versão atual, com `check_updates` desligada ou `state.due` falso).
  - `pub fn newer(release: Option<Release>, current: Version) -> Option<Release>` (só versão maior).
  - `pub fn run() -> Result<i32>`: pega `UPDATE_MUTEX` (sai com 0 se outro roda); `clean_leftovers(temp)`; decide com `should_check`; `http::get(RELEASE_API)` + `parse_release`; sucesso: `state.checked`, grava `update.json`; com versão nova e `auto_update` e `sha256` presente: `install` sem janela, registrando cada passo no `app.log`; senão `popup::show`. Qualquer falha: log, `state.failed`, e devolve `EXIT_RETRY` só se `failed` devolveu `true`, senão 0.
  - Só em `debug_assertions`: a variável `MCHOSE_UPDATE_CURRENT` (ex.: `0.0.1`) substitui a versão atual e ignora o calendário, para ver o popup sem esperar uma release.

- [ ] **Step 1: Write the failing tests**: `should_check_needs_a_release_build_the_option_and_a_due_day`, `only_a_greater_version_is_newer` (igual e menor dão `None`; `0.1.10` contra `0.1.9` dá `Some`), `a_failure_asks_for_a_retry_only_while_attempts_remain` (extraia `fn exit_code_after_failure(state: &mut State, now: u64) -> i32`).
- [ ] **Step 2: Run** `cargo test --locked update::` — Expected: FAIL.
- [ ] **Step 3: Implement** `run`, `should_check`, `newer`, `exit_code_after_failure` e o desvio em `main.rs`.
- [ ] **Step 4: Run** `cargo test --locked` — Expected: PASS.
- [ ] **Step 5: Popup real [precisa de OK]:** `$env:MCHOSE_UPDATE_CURRENT='0.0.1'; cargo run -- --update` mostra o popup com a v0.1.2 do GitHub; clicar **Depois** fecha e sai. Não clicar em "Atualizar agora" (instalaria por cima do programa instalado).
- [ ] **Step 6: Commit** `feat: the --update process`

### Task 10: A bandeja dispara o `--update`

**Files:**
- Create: `src/update/launcher.rs`; Modify: `src/update/mod.rs`, `src/tray.rs`

**Interfaces:**
- Consumes: `WaitableTimer`, `Settings`, `EXIT_RETRY`, `current()`.
- Produces: `pub const FIRST_DELAY: Duration` (5 min), `PERIOD` (24 h), `RETRY` (1 h); `pub fn retry_delay(code: Option<i32>) -> Option<Duration>` (`Some(RETRY)` só para `Some(EXIT_RETRY)`); `pub struct Launcher` com `new() -> Result<Launcher>`, `set_enabled(&mut self, on: bool)` (ligar arma `FIRST_DELAY` se estava desligado; desligar cancela o timer), `handles(&self) -> Vec<HANDLE>` (timer e, se houver, o processo filho), `on_wake(&mut self, handle: HANDLE)`: no timer rearma `PERIOD` e abre `exe --update` se não houver filho vivo; no filho que terminou, lê o código e arma `retry_delay`.
- Em `tray.rs`: o laço troca o vetor fixo de handles por `[wake, settings_changed, open_requested] + launcher.handles()` montado a cada volta; `settings_changed` também relê `check_updates` e chama `launcher.set_enabled(check_updates && update::current().is_some())`; o `Launcher` é criado e habilitado ao iniciar.

- [ ] **Step 1: Write the failing test**: `only_the_retry_exit_code_rearms_the_timer` (`Some(0)`, `Some(1)`, `None` → `None`; `Some(2)` → `Some(RETRY)`).
- [ ] **Step 2: Run** `cargo test --locked update::launcher` — Expected: FAIL.
- [ ] **Step 3: Implement** `Launcher` e a integração em `tray.rs`; manter o laço sem nova acordada: nenhum timeout novo em `MsgWaitForMultipleObjectsEx`. O `--update` aberto não é morto no `close_window`/sair.
- [ ] **Step 4: Run** `cargo test --locked` e `cargo clippy --locked --all-targets -- -D warnings` — Expected: PASS.
- [ ] **Step 5: Commit** `feat: the tray starts the update check`

### Task 11: Instalador reabre o programa

**Files:**
- Modify: `installer/setup.iss`, `installer/test.ps1`

- [ ] **Step 1: Write the failing check** em `installer/test.ps1`, depois do cenário "upgrade while the app runs": novo cenário `--- silent upgrade with /RELAUNCH=1` que faz `Install-App` com argumento extra e afirma que o app **está rodando** em seguida; no cenário já existente (sem o parâmetro) a asserção "the running app was closed" continua. Dê a `Install-App` um parâmetro `[string[]]$Extra = @()`. Como o runner pode não manter o app vivo, só afirme o reinício se o `Start-App` anterior devolveu `$true`; senão `Write-Warning`.
- [ ] **Step 2: Run** `./installer/build.ps1` e `./installer/test.ps1 -Setup target/installer/MchoseAudioSwitcher-Setup-0.1.0.exe -Local` **[precisa de OK: instala e desinstala aqui, mexe no iniciar com o Windows]** — Expected: FAIL no cenário novo.
- [ ] **Step 3: Implement** em `setup.iss`: função `Relaunching: Boolean` em `[Code]` (`ExpandConstant('{param:RELAUNCH|0}') = '1'`) e uma entrada de `[Run]`: `Filename: "{app}\{#ExeName}"; Parameters: "--tray"; Flags: nowait; Check: Relaunching`. A entrada `postinstall skipifsilent` fica como está.
- [ ] **Step 4: Run** o mesmo `test.ps1` — Expected: `installer: all checks passed`.
- [ ] **Step 5: Commit** `feat: the installer reopens the app after an update`

### Task 12: Delay-load, documentação e medição final

**Files:**
- Modify: `build.rs`, `README.md`, `README.pt-BR.md`

- [ ] **Step 1: Delay-load** em `build.rs` (só `CARGO_CFG_TARGET_ENV == "msvc"`): `cargo:rustc-link-lib=delayimp` e `cargo:rustc-link-arg-bins=/DELAYLOAD:winhttp.dll` e `/DELAYLOAD:bcrypt.dll`. Se a ligação falhar com as importações brutas da crate `windows`, deixe só o que ligar e registre o resultado.
- [ ] **Step 2: Medir [precisa de OK: roda o programa]:** com `$env:APP_VERSION='9.9.9'; cargo build --release --locked`, abrir `--tray` e conferir `(Get-Process mchose-v9-pro-audio-switcher).Modules.ModuleName` **sem** `winhttp.dll`; anotar a memória privada (Gerenciador de Tarefas ou `Get-Process`) contra a meta de 5 MB. Se `winhttp.dll` aparecer, não bloqueie: informe ao usuário o custo medido.
- [ ] **Step 3: Documentar** nos dois READMEs: as duas caixas, a consulta diária, o hash conferido e o aviso de que o instalador não é assinado.
- [ ] **Step 4: Run** `cargo test --locked`, `cargo clippy --locked --all-targets -- -D warnings` e `./installer/build.ps1 -Version 9.9.9` — Expected: tudo verde.
- [ ] **Step 5: Commit** `docs: automatic updates`
