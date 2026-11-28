# Trocador de áudio em Rust: plano de implementação

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** App Rust na bandeja do Windows que troca alto-falante e microfone quando o MCHOSE V9 PRO liga ou desliga, com consumo mínimo.

**Architecture:** Um executável com dois modos. O processo da bandeja é Win32 puro: lê o receptor HID, aplica as regras de troca e dorme em um único laço de espera. O processo da janela (`--window`, Slint) é criado sob demanda; os dois conversam por arquivos JSON e eventos nomeados.

**Tech Stack:** Rust 2021 (`x86_64-pc-windows-gnu`), `windows` 0.62.2, `tray-icon` 0.26.1, `slint` 1.18.1 (software renderer), `serde` 1, `serde_json` 1, `anyhow` 1.

**Spec:** `docs/superpowers/specs/2026-11-28-rust-tray-app-design.md`

## Global Constraints

- Sem consultas periódicas e sem temporizadores repetitivos. A única espera com prazo é o atraso de 500 ms depois de um sinal.
- Processo da bandeja: até 5 MB de memória privada (`PrivateMemorySize64`) e 0 de processador parado. Nunca inicializa o Slint.
- Textos da interface em português, copiados como estão neste plano; identificadores em inglês.
- Headset: dispositivo cujo nome contém `MCHOSE V9 PRO`. Receptor: `VID_291D&PID_385D`, `MI_00&COL05`, relatórios de 64 bytes, somente leitura.
- Nunca trocar um padrão que o usuário apontou para outro dispositivo (regra ao desligar).
- Dados em `%APPDATA%\mchose-v9-pro-audio-switcher\`; log limitado a 200 KB.
- Perfil release: `lto = "fat"`, `codegen-units = 1`, `strip = true`, `panic = "abort"`, `opt-level = "s"`.
- Dependências sem recursos padrão desnecessários; Slint com `std`, `compat-1-2`, `backend-winit`, `renderer-software`.
- Trabalhar no branch `rust-tray-app`. Sem push sem pedido do usuário. Sem linhas de atribuição nos commits.
- O script PowerShell só é removido na Task 7, depois do teste manual aprovado.

## Review Focus

1. Desligar e religar em menos de 500 ms: só o estado final é aplicado (Task 1).
2. `settings.json` ou `memory.json` vazio ou corrompido: usa os padrões, sem travar (Task 3).
3. Identificador de dispositivo mudou ou há nomes repetidos: o identificador vence; sem ele, vale o nome (Task 2).
4. Headset já era o padrão na primeira execução e não há memória: ao desligar, vai para outro dispositivo ativo (Task 2).
5. Falha ao trocar um papel ou um fluxo: os demais continuam e o erro é relatado (Task 2).

## Estrutura de arquivos

| Arquivo | Responsabilidade |
|---|---|
| `Cargo.toml`, `build.rs`, `.gitignore` | Projeto, compilação do Slint |
| `src/main.rs` | Argumentos e escolha do modo |
| `src/signal.rs` | Interpretação dos relatórios e atraso de 500 ms |
| `src/model.rs` | Tipos compartilhados |
| `src/switching.rs` | Regras de troca, sobre o trait `AudioSystem` |
| `src/store.rs` | JSON e log |
| `src/view.rs` | Dados da janela (listas e textos), sem Slint |
| `src/tray.rs`, `src/icon.rs` | Processo da bandeja |
| `src/window.rs`, `ui/app.slint` | Processo da janela |
| `src/win/{mod,audio,hid,events,autostart}.rs` | Acesso ao Windows |

Testes unitários ficam em `mod tests` dentro de cada arquivo.

---

### Task 1: Projeto e sinais do receptor

**Files:**
- Create: `Cargo.toml`, `src/main.rs`, `src/signal.rs`
- Modify: `.gitignore` (acrescentar `/target`)

**Interfaces:**
- Produces:
  - `#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)] pub enum Headset { On, Off }`
  - `pub fn parse(report: &[u8]) -> Option<Headset>`
  - `pub struct Debouncer` com `new(delay: Duration)`, `observe(&mut self, h: Headset, now: Instant)`, `take_due(&mut self, now: Instant) -> Option<Headset>`, `wait(&self, now: Instant) -> Option<Duration>`, `reset(&mut self)`

- [ ] **Step 1:** Criar o branch `rust-tray-app` e o pacote `mchose-v9-pro-audio-switcher` (binário de mesmo nome) com as dependências e o perfil release das Global Constraints.
- [ ] **Step 2: Testes que falham** em `src/signal.rs`:

```rust
#[test]
fn reports_map_to_states() {
    assert_eq!(parse(&[0x55, 0x65, 0x00, 0x1A]), Some(Headset::Off));
    assert_eq!(parse(&[0x55, 0x65, 0x64, 0x02]), Some(Headset::On));
    assert_eq!(parse(&[0x55, 0x11, 0x01, 0x00]), Some(Headset::On));
    for other in [&[0x55, 0x11, 0x00][..], &[0x54, 0x65, 0x00], &[0x55, 0x65], &[]] {
        assert_eq!(parse(other), None);
    }
}

#[test]
fn debouncer_applies_only_the_final_state_once() {
    let (ms, t) = (Duration::from_millis, Instant::now());
    let mut d = Debouncer::new(ms(500));
    assert_eq!(d.wait(t), None);
    d.observe(Headset::Off, t);
    assert_eq!(d.take_due(t + ms(499)), None);
    d.observe(Headset::On, t + ms(100));
    assert_eq!(d.take_due(t + ms(600)), Some(Headset::On));
    d.observe(Headset::On, t + ms(700)); // repetido: nada pendente
    assert_eq!(d.wait(t + ms(700)), None);
    // voltar ao estado aplicado antes do prazo cancela a troca
    d.observe(Headset::Off, t + ms(800));
    d.observe(Headset::On, t + ms(900));
    assert_eq!(d.take_due(t + ms(2000)), None);
    d.reset(); // receptor reconectado: o próximo sinal vale de novo
    d.observe(Headset::On, t + ms(2100));
    assert_eq!(d.take_due(t + ms(2600)), Some(Headset::On));
}
```

- [ ] **Step 3:** `cargo test signal` → falha de compilação (itens inexistentes).
- [ ] **Step 4:** Implementar as interfaces. O prazo conta a partir do último sinal que mudou o estado pendente.
- [ ] **Step 5:** `cargo test signal` → 2 testes passam.
- [ ] **Step 6: Commit** `feat: parse receiver reports with debounce`

### Task 2: Modelo e regras de troca

**Files:**
- Create: `src/model.rs`, `src/switching.rs`

**Interfaces:**
- Consumes: `signal::Headset`
- Produces:
  - `Flow { Speaker, Microphone }`, `Role { Console, Multimedia, Communications }`, ambos com `const ALL`
  - `Device { id: String, name: String }`; `pub fn is_headset(d: &Device) -> bool`; `pub fn resolve<'a>(wanted: &Device, active: &'a [Device]) -> Option<&'a Device>`
  - `Choice { Previous, Device(Device) }`
  - `Settings { auto_switch: bool, speaker: Choice, microphone: Choice, autostart_applied: bool }`; `Default` = `true, Previous, Previous, false`; `choice(&self, Flow) -> &Choice`
  - `Memory` com `get(&self, Flow, Role) -> Option<&Device>` e `set(&mut self, Flow, Role, Device)`; `Default` vazio
  - `Status { headset: Option<Headset>, receiver: bool, error: Option<String> }` (`Default`)
  - Todos `Clone + Debug + PartialEq + Serialize + Deserialize`; structs persistidas com `#[serde(default)]`
  - `pub trait AudioSystem { fn active(&self, flow: Flow) -> anyhow::Result<Vec<Device>>; fn default_device(&self, flow: Flow, role: Role) -> anyhow::Result<Option<Device>>; fn set_default(&mut self, flow: Flow, role: Role, id: &str) -> anyhow::Result<()>; }`
  - `pub struct Report { pub changes: Vec<String>, pub errors: Vec<String> }`
  - `pub fn apply(headset: Headset, settings: &Settings, memory: &mut Memory, audio: &mut dyn AudioSystem) -> Report`

**Regras de `apply`** (por fluxo e papel):
- `auto_switch == false`: nenhuma chamada a `set_default`, memória intacta.
- `On`: se o padrão atual não é o headset, memorizá-lo; definir o headset. Headset ausente no fluxo: um erro para o fluxo, sem trocar.
- `Off`: só agir se o padrão atual é o headset. Destino, na ordem: escolha do usuário; memorizado; primeiro ativo que não seja o headset. Sem destino: erro.

- [ ] **Step 1: Testes que falham.** Criar em `switching::tests` um `FakeAudio` (listas ativas por fluxo, mapa de padrões, `fail: Option<(Flow, Role)>`). Dispositivos: `hs`/`mic-hs` (nomes `Headset (MCHOSE V9 PRO)`, `Mic (MCHOSE V9 PRO)`), `echo`, `monitor`, `cam`. Casos e asserções:

| Teste | Cenário | Esperado |
|---|---|---|
| `on_remembers_each_role_then_selects_headset` | padrões: console=`monitor`, multimídia=`monitor`, comunicação=`echo`; mic=`cam` | os 6 padrões são o headset; memória guarda `monitor`, `monitor`, `echo`, `cam` ×3 |
| `on_does_not_remember_the_headset` | memória=`echo`, padrão já é `hs` | memória continua `echo` |
| `off_restores_previous_per_role` | ciclo On → Off do primeiro cenário | padrões voltam a `monitor`, `monitor`, `echo`; mic `cam` |
| `off_uses_chosen_device` | `speaker = Device(echo)`, padrão `hs`, memória `monitor` | `echo` |
| `off_keeps_manual_choice` | padrão `monitor`, escolha `echo` | continua `monitor`, `changes` vazio |
| `off_falls_back_when_chosen_is_gone` | escolha `echo` inativo, memória `monitor` | `monitor` |
| `off_without_memory_picks_other_active` | memória vazia, padrão `hs` | primeiro ativo que não é headset |
| `off_with_only_headset_reports_error` | só o headset ativo | padrão inalterado, `errors` não vazio |
| `disabled_changes_nothing` | `auto_switch = false`, On e Off | padrões e memória inalterados |
| `one_failure_does_not_stop_the_rest` | `fail = (Speaker, Console)` no On | outros 5 são o headset; `errors.len() == 1` |
| `missing_headset_mic_still_switches_speaker` | sem `mic-hs` | alto-falante troca; 1 erro |

E em `model::tests`:

```rust
#[test]
fn resolve_prefers_id_then_name() {
    let d = |id: &str, name: &str| Device { id: id.into(), name: name.into() };
    let active = [d("1", "Alto-falantes"), d("2", "Alto-falantes")];
    assert_eq!(resolve(&d("2", "Alto-falantes"), &active).unwrap().id, "2");
    assert_eq!(resolve(&d("velho", "Alto-falantes"), &active).unwrap().id, "1");
    assert!(resolve(&d("velho", "Outro"), &active).is_none());
}
```

- [ ] **Step 2:** `cargo test` → falha de compilação.
- [ ] **Step 3:** Implementar `model.rs` e `switching.rs`.
- [ ] **Step 4:** `cargo test` → todos passam.
- [ ] **Step 5: Commit** `feat: device switching rules`

### Task 3: Persistência, log e inicialização

**Files:**
- Create: `src/store.rs`, `src/win/mod.rs`, `src/win/autostart.rs`

**Interfaces:**
- Produces:
  - `pub struct Store`; `Store::new(dir: PathBuf)`; `Store::default_dir() -> PathBuf`
  - `load<T: DeserializeOwned + Default>(&self, file: &str) -> T`
  - `save<T: Serialize>(&self, file: &str, value: &T) -> anyhow::Result<()>` (grava em temporário exclusivo do processo e renomeia)
  - `log(&self, line: &str)`; `pub const LOG_LIMIT: u64 = 200 * 1024;` arquivo `app.log`
  - Constantes `SETTINGS = "settings.json"`, `MEMORY = "memory.json"`, `STATUS = "status.json"`
  - `autostart::command(exe: &Path) -> String`, `is_enabled() -> bool`, `set_enabled(on: bool) -> anyhow::Result<()>`; valor `MchoseAudioSwitcher` em `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`

- [ ] **Step 1: Testes que falham** (diretório temporário exclusivo por teste, removido ao fim):

```rust
#[test]
fn missing_empty_or_corrupt_files_load_defaults() {
    assert_eq!(store.load::<Settings>(SETTINGS), Settings::default());
    for junk in ["", "{", "[1,2]"] {
        std::fs::write(dir.join(SETTINGS), junk).unwrap();
        assert_eq!(store.load::<Settings>(SETTINGS), Settings::default());
    }
}
// save_round_trips: salvar Settings{auto_switch:false, speaker:Choice::Device(..)} e uma Memory
//   preenchida; load devolve valores iguais; nenhum arquivo temporário sobra.
// log_is_bounded: 5000 chamadas de log com 100 caracteres; app.log <= LOG_LIMIT + 200
//   e a última linha está presente.

#[test] // em autostart.rs
fn command_quotes_the_path_and_starts_hidden() {
    assert_eq!(command(Path::new(r"C:\A B\x.exe")), r#""C:\A B\x.exe" --tray"#);
}
```

- [ ] **Step 2:** `cargo test` → falha de compilação.
- [ ] **Step 3:** Implementar. O registro usa `RegSetKeyValueW`, `RegGetValueW` e `RegDeleteKeyValueW`; o teste não escreve no registro.
- [ ] **Step 4:** `cargo test` → todos passam.
- [ ] **Step 5: Commit** `feat: settings, log and autostart`

### Task 4: Áudio e receptor no Windows

**Files:**
- Create: `src/win/audio.rs`, `src/win/hid.rs`, `src/win/events.rs`

**Interfaces:**
- Consumes: `AudioSystem`, `Device`, `Flow`, `Role`, `signal::parse`
- Produces:
  - `audio::CoreAudio::new() -> anyhow::Result<CoreAudio>` (inicializa COM; implementa `AudioSystem`)
  - `audio::watch(on_change: impl Fn() + Send + Sync + 'static) -> anyhow::Result<audio::Watcher>` (`IMMNotificationClient`; cancela no `Drop`)
  - `events::Event`: `new() -> Result<Event>` (anônimo), `named(name: &str) -> Result<Event>`, `set(&self)`, `wait(&self)`, `raw(&self) -> HANDLE`; todos auto-reset; `Send + Sync`
  - `events::claim(name: &str) -> Option<events::Claim>` (mutex nomeado; `None` se já existe)
  - Nomes: `Local\MchoseAudioSwitcher.Tray`, `.Window` (mutexes); `.SettingsChanged`, `.StatusChanged`, `.OpenWindow` (eventos, mesmo prefixo)
  - `hid::HidEvent { Connected, Disconnected, Report(Headset) }`
  - `hid::matches_receiver(path: &str) -> bool`
  - `hid::spawn_reader(tx: std::sync::mpsc::Sender<HidEvent>, wake: Arc<Event>) -> anyhow::Result<()>`

- [ ] **Step 1: Teste que falha:**

```rust
#[test]
fn receiver_path_matches_only_col05() {
    assert!(matches_receiver(r"\\?\HID#VID_291D&PID_385D&MI_00&COL05#a&1#{4d1e55b2}"));
    assert!(matches_receiver(r"\\?\hid#vid_291d&pid_385d&mi_00&col05#a&1#{4d1e55b2}"));
    assert!(!matches_receiver(r"\\?\HID#VID_291D&PID_385D&MI_00&COL06#a&1#{4d1e55b2}"));
}
```

E um teste somente leitura, `#[ignore]`, em `audio.rs`: `lists_headset_and_defaults` afirma que cada fluxo tem um ativo com `is_headset` e um padrão `Console`.

- [ ] **Step 2:** `cargo test receiver_path` → falha.
- [ ] **Step 3:** Implementar `events.rs` e `audio.rs`. Troca do padrão por esta interface não documentada (os 10 métodos anteriores só ocupam posição):

```rust
#[windows::core::interface("f8679f50-850a-41cf-9c72-430f290290c8")]
unsafe trait IPolicyConfig: IUnknown {
    // m1..m10: fn mN(&self) -> HRESULT;
    fn SetDefaultEndpoint(&self, id: PCWSTR, role: ERole) -> HRESULT;
}
const POLICY_CONFIG_CLIENT: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);
```

`Flow::Speaker` = `eRender`, `Flow::Microphone` = `eCapture`; nome = `PKEY_Device_FriendlyName`; ativos = `DEVICE_STATE_ACTIVE`. Padrão inexistente devolve `Ok(None)`.

- [ ] **Step 4:** Implementar `hid.rs`: enumerar com `HidD_GetHidGuid` + `CM_Get_Device_Interface_ListW`; abrir com `GENERIC_READ` e compartilhamento de leitura e escrita; `ReadFile` bloqueante em uma thread. Em erro, enviar `Disconnected` e dormir em um evento sinalizado por `CM_Register_Notification` (chegada de interface HID), registrado antes da primeira busca para não perder chegadas. Cada `send` é seguido de `wake.set()`.
- [ ] **Step 5:** `cargo test` e `cargo test -- --ignored lists_headset` → passam.
- [ ] **Step 6: Commit** `feat: core audio, receiver reader and events`

### Task 5: Processo da bandeja

**Files:**
- Create: `src/icon.rs`, `src/tray.rs`
- Modify: `src/main.rs`

**Interfaces:**
- Consumes: tudo das Tasks 1 a 4
- Produces: `icon::rgba(on: bool) -> Vec<u8>` (32×32 RGBA, desenho de headset); `tray::run(open_window: bool) -> anyhow::Result<()>`; `view::status_text(s: &Status) -> &'static str` (arquivo novo `src/view.rs`)

- [ ] **Step 1: Testes que falham:**

```rust
#[test] // icon.rs
fn on_is_colored_and_off_is_grey() {
    let (on, off) = (rgba(true), rgba(false));
    assert_eq!((on.len(), off.len()), (4096, 4096));
    assert!(off.chunks(4).all(|p| p[0] == p[1] && p[1] == p[2]));
    assert!(on.chunks(4).any(|p| p[3] > 0 && p[0] != p[1]));
}

#[test] // view.rs
fn status_texts() {
    let s = |headset, receiver| Status { headset, receiver, error: None };
    assert_eq!(status_text(&s(Some(Headset::On), true)), "ligado");
    assert_eq!(status_text(&s(Some(Headset::Off), true)), "desligado");
    assert_eq!(status_text(&s(None, true)), "aguardando sinal");
    assert_eq!(status_text(&s(None, false)), "receptor não encontrado");
}
```

- [ ] **Step 2:** `cargo test` → falha. Implementar `icon.rs` e `status_text`; rodar de novo → passa.
- [ ] **Step 3:** Implementar `tray::run`:
  - Instância única com `claim(...Tray)`; se já existe, `main` sinaliza `OpenWindow` e sai.
  - Menu: `Abrir`, item marcável `Troca automática`, `Sair`. Dica: `MCHOSE V9 PRO: {status_text}`. Clique esquerdo abre a janela.
  - Laço único com `MsgWaitForMultipleObjectsEx` sobre: evento do HID, `SettingsChanged`, `OpenWindow` e mensagens; prazo = `Debouncer::wait`, senão `INFINITE`.
  - Estado devido: ler `Settings` e `Memory` do disco, chamar `apply`, gravar `Memory`, registrar `Report` no log, gravar `Status` (com o primeiro erro), atualizar ícone e dica, sinalizar `StatusChanged`.
  - `Connected`/`Disconnected` atualizam `Status`; `Disconnected` zera o estado e chama `Debouncer::reset`.
  - Janela: guardar o `Child` de `current_exe --window`. Se vivo, `FindWindowW` pelo título `MCHOSE V9 PRO`, restaurar e trazer à frente; senão iniciar. `Sair` encerra o filho e o laço.
  - Primeira execução (`!autostart_applied`): `set_enabled(true)`, marcar e gravar.
- [ ] **Step 4:** `main.rs`: `#![windows_subsystem = "windows"]`; sem argumento = bandeja e abre a janela; `--tray` = só bandeja; `--window` = janela (provisoriamente retorna `Ok`). Erro fatal vai para o log.
- [ ] **Step 5:** `cargo build --release`, `cargo test`, `cargo clippy --all-targets -- -D warnings` → sem erros.
- [ ] **Step 6: Commit** `feat: tray process`

### Task 6: Janela

**Files:**
- Create: `ui/app.slint`, `build.rs`, `src/window.rs`
- Modify: `src/view.rs`, `src/main.rs`, `Cargo.toml` (`slint-build` 1.18.1)

**Interfaces:**
- Consumes: `Store`, `CoreAudio`, `audio::watch`, `autostart`, `events`, `status_text`
- Produces:
  - `view::options(choice: &Choice, active: &[Device]) -> (Vec<String>, usize)`
  - `view::choice_at(index: usize, current: &Choice, active: &[Device]) -> Choice`
  - `window::run() -> anyhow::Result<()>`

- [ ] **Step 1: Testes que falham:**

```rust
#[test]
fn lists_previous_then_other_devices() {
    let active = [hs(), echo(), monitor()];
    let (items, sel) = options(&Choice::Previous, &active);
    assert_eq!(items, ["O que estava antes", "Echo", "Monitor"]);
    assert_eq!(sel, 0);
    assert_eq!(options(&Choice::Device(monitor()), &active).1, 2);
    assert_eq!(choice_at(1, &Choice::Previous, &active), Choice::Device(echo()));
    assert_eq!(choice_at(0, &Choice::Device(echo()), &active), Choice::Previous);
}

#[test]
fn missing_choice_stays_listed_and_preserved() {
    let chosen = Choice::Device(echo());
    let active = [hs(), monitor()];
    let (items, sel) = options(&chosen, &active);
    assert_eq!(items, ["O que estava antes", "Monitor", "Echo (indisponível)"]);
    assert_eq!(sel, 2);
    assert_eq!(choice_at(2, &chosen, &active), chosen);
}
```

- [ ] **Step 2:** `cargo test view` → falha. Implementar; rodar → passa.
- [ ] **Step 3:** `ui/app.slint`, título `MCHOSE V9 PRO`, com os widgets de `std-widgets.slint` (`CheckBox`, `ComboBox`) e este conteúdo, na ordem: `Headset: ● {estado}`; `Troca automática`; `Com o headset desligado, usar:`; `Alto-falante`; `Microfone`; `Iniciar com o Windows`; linha de erro visível só quando houver erro.
- [ ] **Step 4:** `window::run`: instância única com `claim(...Window)`; carregar dados; cada alteração relê `Settings`, muda um campo, grava e sinaliza `SettingsChanged`; threads esperando `StatusChanged` e o aviso do `watch` chamam `slint::invoke_from_event_loop` para recarregar; `Iniciar com o Windows` chama `set_enabled` e mostra o erro. Fechar a janela encerra o processo.
- [ ] **Step 5:** `cargo build --release`, `cargo test`, `cargo clippy --all-targets -- -D warnings` → sem erros.
- [ ] **Step 6: Commit** `feat: settings window`

### Task 7: Verificação, consumo e migração

**Files:**
- Modify: `README.md`, `.gitignore`
- Delete: `troca-audio.ps1`

- [ ] **Step 1:** Encerrar o processo do script (sem apagar o atalho) e iniciar `target\release\mchose-v9-pro-audio-switcher.exe`.
- [ ] **Step 2: Teste manual com o usuário.** Parar e pedir. Conferir pelo `app.log` e pelo menu de som:
  - ligar e desligar com `O que estava antes` e com um dispositivo escolhido, alto-falante e microfone;
  - escolha manual preservada; troca automática desligada pela bandeja;
  - desconectar e reconectar o receptor; suspender e retomar o PC;
  - reiniciar o Explorer (o ícone volta); abrir o programa de novo (a janela aparece); `Sair` fecha tudo.

  Se falhar, reativar o script pelo atalho e corrigir antes de seguir.
- [ ] **Step 3: Medir** o processo da bandeja sem janela, 60 s parado, antes e depois de abrir e fechar a janela:

```powershell
$p = Get-Process mchose-v9-pro-audio-switcher; $c = $p.CPU; Start-Sleep 60; $p.Refresh()
"{0:N1} MB privados; CPU {1:N3} s em 60 s; threads {2}" -f ($p.PrivateMemorySize64/1MB), ($p.CPU-$c), $p.Threads.Count
```

Meta: até 5 MB e 0,000 s. Acima disso, informar o valor e a causa ao usuário antes de concluir. Medir também a janela aberta e confirmar que o processo dela some ao fechar.
- [ ] **Step 4: Migrar** (com o Step 2 aprovado): sair do programa; copiar o executável para `%LOCALAPPDATA%\Programs\mchose-v9-pro-audio-switcher\`; apagar `Troca Audio Headset.lnk`; iniciar a cópia instalada com `--tray`, desmarcar e marcar `Iniciar com o Windows` e conferir que o valor do registro aponta para ela.
- [ ] **Step 5:** Remover `troca-audio.ps1`; reescrever o README (o que faz, só V9 PRO, compilação com `cargo build --release`, instalação, dados em `%APPDATA%`, sinais do receptor, medições, remoção); manter `escutar-receptor.ps1`.
- [ ] **Step 6:** `cargo test` → passa. **Commit** `docs: replace the PowerShell script with the Rust app`
