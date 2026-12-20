# Challenge 1 — Build Your Own wc (`ccwc`) en Rust

Enunciado: https://codingchallenges.fyi/challenges/challenge-wc
Fecha: 2026-12-20 · Referencia comparada: GNU coreutils `wc` 9.12

## Uso

```sh
cargo build --release
target/release/ccwc [-clmw] [file ...]   # sin archivo o con "-" lee stdin
cargo test                              # 6 unit tests + 6 tests end-to-end (uno por paso)
```

## Estructura

| Archivo | Qué contiene |
|---|---|
| `src/lib.rs` | Lógica pura de conteo (`count`), detección del locale. Sin I/O de consola → testeable. |
| `src/main.rs` | CLI: parseo de argumentos, formato de salida, errores, atajo de `-c`. |
| `tests/cli.rs` | Un test por cada paso del challenge contra el binario real. |
| `tests/fixtures/test.txt` | Archivo de prueba oficial (The Art of War, UTF-8 con BOM y CRLF). |

Separar `lib.rs` de `main.rs` es el patrón idiomático en Rust: la lógica se prueba con unit tests sin lanzar procesos.

## Decisiones y alternativas

### 1. Cómo leer: streaming en bloques vs. todo a memoria
- **Alternativa A:** `fs::read_to_string` → simple, pero carga todo en RAM y **falla con UTF-8 inválido**.
- **Alternativa B:** `BufRead::lines()` → asigna un `String` por línea, también exige UTF-8 válido y pierde la información de si la última línea tenía `\n`.
- **Elegida:** leer `&[u8]` en bloques de 64 KiB y contar todo en **una sola pasada**. Memoria constante, funciona con pipes, archivos binarios y archivos de GB.
- Consecuencia: el estado (`in_word`) debe sobrevivir entre bloques, porque una palabra o un carácter UTF-8 puede quedar partido entre dos `read`. Hay un test (`chunk_boundaries_do_not_matter`) con un lector que entrega **un byte por llamada** para demostrarlo.

### 2. `-l`: líneas = número de `\n`
`wc` no cuenta "líneas", cuenta saltos de línea (POSIX). `printf 'a\nb' | wc -l` → `1`. CRLF no afecta: el `\r` es whitespace y el `\n` cuenta.

### 3. `-w`: qué es una palabra
Una palabra es una secuencia maximal de bytes que no son whitespace; se cuenta la **transición** whitespace → no-whitespace.
- Trampa encontrada: `u8::is_ascii_whitespace` de Rust **no incluye `\v` (0x0B)**, mientras que `isspace()` de C sí. Por eso definimos `is_space` a mano con el conjunto POSIX: espacio, `\t \n \v \f \r`.
- Limitación: GNU wc en locale UTF-8 también considera algunos espacios Unicode (vía `iswspace`). Para el test no cambia el resultado (58164).

### 4. `-m`: caracteres y locale
- Truco de UTF-8: los bytes de continuación siempre tienen la forma `10xxxxxx`. **Contar los bytes que no son de continuación = contar caracteres**, sin estado y sin decodificar. Funciona aunque un carácter quede partido entre bloques.
- Alternativa descartada: `std::str::from_utf8` por bloque → falla en los cortes y con bytes inválidos.
- Locale: precedencia POSIX `LC_ALL` > `LC_CTYPE` > `LANG`. Si contiene `UTF-8`, cuenta caracteres; si no (`C`, `POSIX`), `-m` == `-c` (lo exige el enunciado).
  - En esta máquina `LANG=C` pero `LC_ALL=en_US.UTF-8` → gana `LC_ALL` → UTF-8. Un buen ejemplo de por qué importa la precedencia.
  - `LC_ALL=C ccwc -m test.txt` → `342190`, igual que GNU.
- Limitación: los bytes UTF-8 inválidos que no son de continuación cuentan como carácter. GNU tiene reglas más finas.
- 342190 − 339292 = 2898 bytes "extra" de caracteres multibyte (incluido el BOM `EF BB BF`).

### 5. Argumentos a mano vs. `clap`
Con 4 flags, `clap` añade dependencias y tiempo de compilación sin aportar mucho. A mano se aprenden las convenciones Unix: flags agrupados (`-lw`), `--` como fin de opciones, `-` = stdin, y opciones largas (`--lines`…). El orden de salida siempre es líneas, palabras, chars, bytes, sin importar el orden de los flags (como GNU).

### 6. Formato de salida (ingeniería inversa de GNU)
- Un solo contador y una sola entrada → sin relleno (`7145 test.txt`).
- Si no: el ancho es el número de dígitos del **tamaño total** de los archivos regulares; mínimo 7 si alguna entrada no es un archivo regular (un pipe no tiene tamaño conocido). Por eso `cat f | wc` sale con ancho 7 y `wc f` con ancho 6.
- Con varios archivos se imprime una línea `total`.

### 7. Errores
Un archivo que no existe se reporta por stderr, se siguen procesando los demás y se sale con código 1, igual que `wc`. El `io::Error` de Rust añade `(os error 2)`; lo quitamos para igualar el mensaje.

### 8. Rendimiento: el atajo de `-c`
Con un archivo de 98 MB:

| | GNU wc | ccwc v1 | ccwc v2 |
|---|---|---|---|
| default | 298 ms | 210 ms | 210 ms |
| `-c` | **1 ms** | 209 ms | **1 ms** |
| `-m` | 299 ms | 211 ms | 211 ms |

GNU no lee el archivo para `-c`: le pregunta el tamaño al sistema de ficheros (`fstat`). Lo copiamos con `File::metadata()`, **excepto si el tamaño es 0**, porque archivos como `/proc/cpuinfo` reportan 0 y sí tienen contenido.
ccwc es más rápido que GNU en los demás modos porque no hace decodificación multibyte real ni consulta `iswspace`, que es justo la limitación de las secciones 3 y 4.

## Verificación
Comparado byte a byte contra GNU wc: `-c`, `-l`, `-w`, `-m`, default, stdin por pipe, `< archivo`, varios archivos + total, flags agrupados, `LC_ALL=C`, `\v`, entrada vacía y archivo inexistente.

## Ideas para profundizar
- Contar palabras con `iswspace` Unicode real (crate `unicode-segmentation` o decodificación manual) y medir cuánto cuesta.
- `-L` (longitud de la línea más larga) y `--files0-from`.
- Vectorizar el conteo de `\n` (crate `memchr`/`bytecount`, SIMD) y comparar.
- Leer el `wc.c` de coreutils para ver cómo resuelve UTF-8 inválido.
