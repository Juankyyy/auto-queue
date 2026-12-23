<p align="center">🌐 <a href="README.md"><strong>Read in English</strong></a></p>

<p align="center">
  <img src="assets/templates/logo.png" alt="LoL Auto Queue" width="160" />
</p>

<h1 align="center">LoL Auto Queue</h1>

<p align="center">
  Acepta partidas de League of Legends automáticamente.
</p>

<p align="center">
  <img src="https://img.shields.io/badge/Python-3.12-blue?logo=python&logoColor=white" alt="Python 3.12" />
  <img src="https://img.shields.io/badge/Windows-10%20%2F%2011-0078D4?logo=windows&logoColor=white" alt="Windows" />
  <img src="https://img.shields.io/badge/UI-Tkinter-green" alt="Tkinter" />
  <img src="https://img.shields.io/badge/Visi%C3%B3n-OpenCV-red?logo=opencv" alt="OpenCV" />
</p>

---

## ¿Qué es?

**LoL Auto Queue** es una aplicación de escritorio para Windows que vigila tu pantalla y **acepta sola la partida** cuando aparece el popup de *"Partida encontrada"* del cliente de League of Legends. Ideal para esos momentos en los que estás en cola y te alejas del PC unos minutos.

Detecta el botón **¡ACEPTAR!** por reconocimiento de imagen (OpenCV Template Matching, con respaldo por detección de color) y hace clic por ti con un pequeño retardo aleatorio para un comportamiento más natural.

> ### ⚠️ Uso responsable
>
> **Esta app solo está pensada para ausencias cortas** (ir al baño, ir a la cocina por algo de comer, etc.).
>
> **No la uses para ausentarte mucho tiempo ni para abandonar colas: si la activas debes estar listo para jugar** cuando empiece la partida.

## Características

- ✅ **Auto-aceptación** del popup de partida encontrada.
- 🎯 **Detección triple-escala**: Template Matching en grises (0.85/1.0/1.18×) + respaldo por color cyan, con conciencia DPI.
- ⏱️ **Delay configurable** (0.1 – 3.0 s) con variación aleatoria anti-detección.
- 🎚️ **Umbral de detección ajustable** (50 – 99 %).
- 🔒 **Auto-desactivación** tras aceptar, o modo continuo por si alguien cancela la cola.
- 📸 **Calibración**: captura tu propio template si cambias de resolución.
- 🖥️ **Ventana única frameless** (sin bordes de Windows), arrastrable, con páginas de inicio/ajustes/estadísticas y soporte de teclado.
- 🔔 **Bandeja del sistema**: icono con punto verde de estado, menú (activar/desactivar, configuraciones, cerrar) y clic para mostrar la ventana.
- 📊 **Estadísticas** por día, semana, mes y año con navegación por periodos: partidas, activaciones, tiempo activo y promedios.
- 💾 **Persistencia**: ajustes, estadísticas y posición de la ventana se guardan entre sesiones (`config.json`, `stats.json`).
- 📝 **Registro colapsable** de eventos en la ventana principal.
- 🛡️ **Instancia única**: no se abre dos veces; reabrirla muestra la ventana existente.

## Instalación

Requisitos: **Windows 10/11** con **Python 3.12**.

```bat
pip install -r requirements.txt
```

O simplemente haz doble clic en `LoLAutoQueue.bat`.

Para generar el `.exe` portable (en `.venv` aislado):

```bat
build.bat
```

## Uso

1. Abre la app y pulsa **ACTIVAR BOT** (clic o `Enter`/`Espacio` con el botón enfocado).
2. Entra en cola en League of Legends.
3. Cuando aparezca la partida, el bot la acepta solo. 🎮
4. (Opcional) Abre la **página de ajustes** para calibrar el template con **Capturar Nuevo Template** teniendo el popup visible (te da 3 segundos).

> ⚠️ Úsalo bajo tu responsabilidad. La automatización de clientes de juego puede ir en contra de los términos de servicio de Riot Games.

## Configuración

Los ajustes se guardan automáticamente en `config.json`:

| Clave             | Descripción                              | Defecto |
|-------------------|------------------------------------------|---------|
| `delay`           | Segundos antes de hacer clic             | `0.5`   |
| `threshold`       | Confianza mínima de detección (0–1)      | `0.8`   |
| `auto_deactivate` | Apagarse tras aceptar una partida        | `true`  |
| `close_to_tray`   | La ✕ minimiza a bandeja en vez de salir  | `true`  |
| `log_visible`     | Mostrar el registro al arrancar          | `true`  |
| `lang`            | Idioma de la interfaz (`en`/`es`, reinicia) | `"en"` |
| `pos`             | Última posición `[x, y]` (se guarda sola)| `null`  |

## Estructura del proyecto

```
auto-queue/
├── src/                 # Código Python (main, bot, stores, tray, icons, paths)
├── assets/              # Recursos empaquetados en el .exe
│   ├── icons/           # app_icon.ico/.png
│   ├── fonts/           # fa-solid-900.ttf (Font Awesome, CC BY 4.0)
│   └── templates/       # logo.png, accept_btn.png (botón ¡ACEPTAR!)
├── scripts/             # build.bat, LoLAutoQueue.spec
├── LoLAutoQueue.bat   # Lanzador con doble clic
├── tests/               # pytest: stores, bot y loop (sin display)
├── requirements.txt     # Dependencias pineadas
├── requirements-dev.txt # Dependencias dev (ruff, pytest, pyinstaller)
├── config.json          # Ajustes (se genera solo, ignorado por git)
└── stats.json           # Estadísticas (se genera solo, ignorado por git)
```

## Tecnologías

- **Tkinter** — interfaz gráfica frameless
- **OpenCV + NumPy** — Template Matching y detección por color
- **PyAutoGUI + Pillow** — captura de pantalla y clic
- **pystray** — icono de bandeja del sistema
- **Font Awesome Free** — iconos de la interfaz ([CC BY 4.0](https://fontawesome.com/license/free))

## Desarrollo

```bat
pip install -r requirements-dev.txt
python -m ruff check .
python -m pytest tests -q
```

El CI ejecuta lint + tests en cada push/PR a `main`/`dev`.

### Vista previa de escritorio en Rust

La versión Rust de `dev` incluye Inicio, Ajustes, interfaz en español e inglés e icono en el área de notificación de Windows. El bot inicia desactivado. Mientras convivan ambas versiones, usa un perfil separado para la vista previa y activa solo un bot a la vez. Consulta [Desarrollo en Rust](rust-app/README.md) para compilar y probar.

Al calibrar, la aplicación se minimiza para no tapar el cliente de League. Si falla la calibración, el registro distingue entre problemas al capturar el cliente, el botón de aceptar no detectado y errores al preparar o guardar la plantilla.
La vista previa de Rust incluye plantillas para el botón en español y en inglés; la apariencia en inglés aún necesita validación con el cliente real.
Al activar el bot, la ventana también se minimiza. Si no se puede capturar el cliente, el registro lo indica y avisa cuando vuelve a estar disponible.

## Licencia

GPL-3.0 — ver [LICENSE](LICENSE).

---

<p align="center">
  <img src="assets/icons/app_icon.png" alt="icono" width="48" />
  <br />
  Hecho para no perder ni una cola. 🎮
</p>
