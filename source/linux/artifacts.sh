# Relative to the Linux staging directory and the installed lib directory.
desktop_tools=(inkflow-panel inkflow-config inkflow-settings inkflow-mcp)
core_outputs=(libinkflow_core.so inkflow-dict voice/inkflow-voice)
voice_libraries=(libonnxruntime.so libsherpa-onnx-c-api.so)
caps=glibc-hwcaps/x86-64-v3
artifacts=(
    "${core_outputs[@]}" "$caps/libinkflow_core.so"
    libinkflow.so inkflow-lookup "${desktop_tools[@]}" "${voice_libraries[@]/#/voice/}"
)
if [[ -x $(dirname "${BASH_SOURCE[0]}")/build/inkflow-ibus ]]; then
    artifacts+=(inkflow-ibus)
fi
