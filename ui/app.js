const invoke = window.__TAURI__?.core?.invoke;
const listen = window.__TAURI__?.event?.listen;
const $ = (id) => document.getElementById(id);

let toastTimer;
let captureListenersReady = false;
let captureAvailable = false;
let captureActive = false;
let captureRequesting = false;
let frameCount = 0;
let frameWindowStarted = Date.now();
let agentConnected = false;
let taskSending = false;
let observerActive = false;

function showToast(message, kind = "info") {
  const toast = $("toast");
  toast.textContent = message;
  toast.dataset.kind = kind;
  toast.classList.add("visible");
  window.clearTimeout(toastTimer);
  toastTimer = window.setTimeout(() => toast.classList.remove("visible"), 4800);
}

function setCheck(id, ok, detail) {
  $(id).textContent = detail;
  $(id).className = ok ? "diag-check good" : "diag-check bad";
}

function renderCaptureState() {
  const stage = document.querySelector(".screen-stage");
  stage.classList.toggle("is-streaming", captureActive);

  $("captureState").textContent = captureActive
    ? "LIVE"
    : captureRequesting
      ? "REQUESTING"
      : "NOT SHARING";
  $("captureState").className = captureActive
    ? "state-pill connected"
    : "state-pill neutral";

  $("startCaptureButton").disabled =
    !invoke || !captureAvailable || captureActive || captureRequesting;
  $("stopCaptureButton").disabled =
    !invoke || (!captureActive && !captureRequesting);
  $("includeScreen").disabled = !agentConnected || !captureActive;
  $("observationGoal").disabled = !agentConnected || !captureActive || observerActive;
  $("startObservationButton").disabled = !agentConnected || !captureActive || observerActive;
  $("stopObservationButton").disabled = !observerActive;

  $("screenStatusText").innerHTML = captureActive
    ? "<i></i> Screen stream active"
    : captureRequesting
      ? "<i></i> Waiting for Linux permission…"
      : "<i></i> Waiting for your permission";

  if (!captureActive) {
    $("screenImage").removeAttribute("src");
    if (!captureRequesting) {
      $("screenFrameRate").textContent = captureAvailable
        ? "PIPEWIRE · READY WHEN APPROVED"
        : "SCREEN SHARING NOT AVAILABLE";
    }
  }
}

async function installCaptureListeners() {
  if (captureListenersReady || !listen) return;

  try {
    await listen("screen-frame", (event) => {
      if (typeof event.payload !== "string" || !event.payload.startsWith("data:image/jpeg;base64,")) {
        showToast("Received an invalid screen frame.", "error");
        return;
      }

      $("screenImage").src = event.payload;
      captureRequesting = false;
      captureActive = true;
      renderCaptureState();

      frameCount += 1;
      const now = Date.now();
      const elapsed = now - frameWindowStarted;
      if (elapsed >= 1000) {
        $("screenFrameRate").textContent =
          `LIVE VIEW · ~${Math.round((frameCount * 1000) / elapsed)} FPS`;
        frameCount = 0;
        frameWindowStarted = now;
      }
    });

    await listen("screen-error", (event) => {
      captureActive = false;
      captureRequesting = false;
      renderCaptureState();
      if (event.payload) showToast(String(event.payload), "error");
    });

    await listen("screen-ended", () => {
      captureActive = false;
      captureRequesting = false;
      observerActive = false;
      $("observationStatus").textContent = "Screen stream ended; live feed to agent stopped.";
      renderCaptureState();
    });

    await listen("agent-observation", (event) => {
      if (typeof event.payload === "string" && event.payload.trim()) {
        addChatMessage("assistant", event.payload);
      }
    });

    await listen("observation-error", (event) => {
      observerActive = false;
      $("observationStatus").textContent = "Live feed stopped because the agent connection reported an error.";
      renderCaptureState();
      if (event.payload) showToast(String(event.payload), "error");
    });

    await listen("observation-ended", () => {
      observerActive = false;
      $("observationStatus").textContent = "Live feed to agent is off. Screen sharing may remain active.";
      renderCaptureState();
    });

    captureListenersReady = true;
  } catch (error) {
    showToast(`Could not initialize screen events: ${String(error)}`, "error");
  }
}

function setAgentConnected(connected) {
  agentConnected = connected;
  $("agentState").textContent = connected ? "READY" : "DISCONNECTED";
  $("agentState").className = connected ? "state-pill connected" : "state-pill neutral";
  $("taskInput").disabled = !connected || taskSending;
  $("sendTaskButton").disabled = !connected || taskSending;
  $("includeScreen").disabled = !connected || !captureActive;
  $("taskStatus").textContent = connected
    ? (captureActive ? "OpenCode connected · screen stream available" : "OpenCode connected")
    : "Connect OpenCode to begin";
  $("observationGoal").disabled = !connected || !captureActive || observerActive;
  $("startObservationButton").disabled = !connected || !captureActive || observerActive;
  $("stopObservationButton").disabled = !observerActive;
  $("connectButton").disabled = connected;
  $("connectButton").textContent = connected ? "Agent connected" : "Connect OpenCode";
}

function addChatMessage(role, text, extraClass = "") {
  $("chatWelcome")?.remove();
  const node = document.createElement("div");
  node.className = `chat-message ${role} ${extraClass}`.trim();
  node.textContent = text;
  $("chatHistory").appendChild(node);
  $("chatHistory").scrollTop = $("chatHistory").scrollHeight;
  return node;
}

async function refreshDiagnostics() {
  if (!invoke) {
    $("appStateText").textContent = "Open the desktop app";
    $("refreshLabel").textContent = "Browser preview";
    $("startCaptureButton").disabled = true;
    $("stopCaptureButton").disabled = true;
    $("connectButton").disabled = true;
    $("stopButton").disabled = true;
    return;
  }

  $("appStateText").textContent = "Checking your system";
  $("refreshLabel").textContent = "Checking…";
  $("refreshButton").disabled = true;

  try {
    const result = await invoke("get_diagnostics");

    $("osValue").textContent = result.operatingSystem || "Unknown";
    $("sessionValue").textContent = [result.desktopEnvironment, result.sessionType]
      .filter(Boolean)
      .join(" · ");
    $("portalValue").textContent = result.xdgPortalAvailable ? "Available" : "Not detected";
    $("pipewireValue").textContent = result.pipewireAvailable
      ? "Installed"
      : "Not found in PATH";

    setCheck("osCheck", result.operatingSystem === "linux", result.operatingSystem === "linux" ? "✓" : "!");
    setCheck("sessionCheck", result.sessionType !== "unknown", result.sessionType !== "unknown" ? "✓" : "!");
    setCheck("portalCheck", result.xdgPortalAvailable, result.xdgPortalAvailable ? "✓" : "!");
    setCheck("pipewireCheck", result.pipewireAvailable, result.pipewireAvailable ? "✓" : "!");

    $("appStateText").textContent =
      result.operatingSystem === "linux" ? "Linux environment detected" : "Platform check complete";
    $("refreshLabel").textContent = "Just now";

    const connected = result.opencodeServerReachable;
    setAgentConnected(Boolean(result.opencodeSessionConnected));
    if (!result.opencodeSessionConnected && connected) {
      $("agentState").textContent = "SERVER READY";
      $("agentState").className = "state-pill connected";
    }

    if (result.opencodeServerReachable && !result.opencodeServerOwned) {
      $("connectionMessage").textContent =
        "An OpenCode server is already running outside this app.";
    } else if (result.opencodeInstalled) {
      $("connectionMessage").textContent = result.opencodeVersion
        ? `Detected: ${result.opencodeVersion}`
        : "OpenCode is installed.";
    } else {
      $("connectionMessage").textContent = "OpenCode was not found in the app's PATH.";
    }

    $("connectButton").disabled = Boolean(result.opencodeSessionConnected) || (!result.opencodeInstalled && !connected);
    $("stopButton").disabled = !result.opencodeServerOwned;

    captureAvailable = Boolean(result.xdgPortalAvailable && result.pipewireAvailable);
    if (!captureAvailable && !captureActive && !captureRequesting) {
      $("screenStatusText").innerHTML = "<i></i> Portal or PipeWire is not available";
    }
    renderCaptureState();
  } catch (error) {
    $("appStateText").textContent = "Diagnostics unavailable";
    $("refreshLabel").textContent = "Check failed";
    showToast(String(error), "error");
  } finally {
    $("refreshButton").disabled = false;
  }
}

async function startScreenCapture() {
  if (!invoke || !captureAvailable || captureActive || captureRequesting) return;

  captureRequesting = true;
  renderCaptureState();

  try {
    const message = await invoke("start_screen_capture");
    showToast(message, "success");
  } catch (error) {
    captureRequesting = false;
    renderCaptureState();
    showToast(String(error), "error");
  }
}

async function stopScreenCapture() {
  if (!invoke || (!captureActive && !captureRequesting)) return;

  $("stopCaptureButton").disabled = true;
  try {
    const message = await invoke("stop_screen_capture");
    captureActive = false;
    captureRequesting = false;
    renderCaptureState();
    showToast(message, "success");
  } catch (error) {
    showToast(String(error), "error");
    renderCaptureState();
  }
}

async function startLiveObservation() {
  if (!invoke || !agentConnected || !captureActive || observerActive) return;
  const objective = $("observationGoal").value.trim();
  if (!objective) {
    showToast("Describe what the agent should watch for.", "error");
    return;
  }

  $("startObservationButton").disabled = true;
  $("observationStatus").textContent = "Connecting the live PipeWire feed to OpenCode…";
  try {
    const message = await invoke("start_live_observation", { objective });
    observerActive = true;
    $("observationStatus").textContent = "LIVE TO AGENT · newest frames are forwarded as the model processes them.";
    renderCaptureState();
    showToast(message, "success");
  } catch (error) {
    observerActive = false;
    $("observationStatus").textContent = "Live feed could not be started.";
    renderCaptureState();
    showToast(String(error), "error");
  }
}

async function stopLiveObservation() {
  if (!invoke || !observerActive) return;
  $("stopObservationButton").disabled = true;
  try {
    const message = await invoke("stop_live_observation");
    observerActive = false;
    $("observationStatus").textContent = "Live feed to agent is off. Screen sharing remains active.";
    renderCaptureState();
    showToast(message, "success");
  } catch (error) {
    showToast(String(error), "error");
    renderCaptureState();
  }
}

async function connectOpenCode() {
  $("connectButton").disabled = true;
  $("connectionMessage").textContent = "Starting or checking OpenCode…";
  try {
    const serverMessage = await invoke("start_opencode_server");
    $("connectionMessage").textContent = "Creating your OpenCode session…";
    const sessionMessage = await invoke("connect_agent_session");
    setAgentConnected(true);
    $("connectionMessage").textContent = "OpenCode session is ready.";
    showToast(`${serverMessage} ${sessionMessage}`, "success");
  } catch (error) {
    showToast(String(error), "error");
  } finally {
    await refreshDiagnostics();
  }
}

async function stopOpenCode() {
  $("stopButton").disabled = true;
  try {
    const message = await invoke("stop_opencode_server");
    showToast(message, "success");
  } catch (error) {
    showToast(String(error), "error");
  } finally {
    await refreshDiagnostics();
  }
}


async function sendTask(event) {
  event.preventDefault();
  if (!agentConnected || taskSending) return;

  const input = $("taskInput");
  const prompt = input.value.trim();
  if (!prompt) return;

  const includeScreen = $("includeScreen").checked && captureActive && $("screenImage").src;
  const screenshot = includeScreen ? $("screenImage").src : null;

  addChatMessage("user", prompt + (screenshot ? "\n\n[Current screen attached]" : ""));
  const pending = addChatMessage("assistant", "Working on your task…", "pending");
  input.value = "";
  taskSending = true;
  setAgentConnected(true);
  $("taskInput").disabled = true;
  $("sendTaskButton").disabled = true;
  $("taskStatus").textContent = "Agent is working…";

  try {
    const response = await invoke("send_agent_message", {
      prompt,
      screenshotDataUrl: screenshot
    });
    pending.remove();
    addChatMessage("assistant", response || "The agent completed without a text reply.");
  } catch (error) {
    pending.remove();
    addChatMessage("assistant", String(error), "error");
  } finally {
    taskSending = false;
    setAgentConnected(agentConnected);
    $("taskInput").focus();
    $("taskStatus").textContent = captureActive
      ? "OpenCode connected · screen available"
      : "OpenCode connected";
  }
}
\n$("refreshButton").addEventListener("click", refreshDiagnostics);
$("startCaptureButton").addEventListener("click", startScreenCapture);
$("stopCaptureButton").addEventListener("click", stopScreenCapture);
$("connectButton").addEventListener("click", connectOpenCode);
$("stopButton").addEventListener("click", stopOpenCode);
$("taskForm").addEventListener("submit", sendTask);
$("startObservationButton").addEventListener("click", startLiveObservation);
$("stopObservationButton").addEventListener("click", stopLiveObservation);

installCaptureListeners();
refreshDiagnostics();
