/* oxlint-disable react-perf/jsx-no-new-object-as-prop, react-perf/jsx-no-new-function-as-prop -- Static terminal input scene. */
import React, { useCallback, useEffect, useRef, useState } from "react";
import { AppRegistry, Pressable, View } from "react-native";
import { PaseoTerminalView } from "../modules/paseo-terminal";
import { PaseoTerminalInputView } from "../modules/paseo-terminal/terminal-input-view";

const FG = 0xffe5e5e5;
const GREEN = 0xff5fd75f;
const COLUMNS = 60;
const ROWS = 12;
const THEME = { background: 0xff1e1e1e, cursor: 0xffcccccc, selectionBackground: 0xff264f78 };

function row(text, fg = FG) {
  const padded = text.slice(0, COLUMNS).padEnd(COLUMNS, " ");
  const cells = [];
  for (const ch of padded) cells.push(ch.length, /[ᄀ-ᇿ가-힯一-鿿]/u.test(ch) ? 2 : 1);
  // Wide characters take two columns, so trim the padding that would overflow.
  return { text: padded, cells, styles: [COLUMNS, fg, 0, 0] };
}

function InputFixture() {
  const [log, setLog] = useState([]);
  const [metrics, setMetrics] = useState(null);
  const [layout, setLayout] = useState(null);
  const inputRef = useRef(null);
  const push = useCallback((line) => setLog((prev) => [...prev.slice(-(ROWS - 3)), line]), []);
  const focus = useCallback(() => inputRef.current?.focusInput(), []);
  useEffect(() => {
    const id = setTimeout(focus, 300);
    return () => clearTimeout(id);
  }, [focus]);
  const size =
    metrics && layout
      ? `${Math.floor(layout.width / metrics.cellWidth)}x${Math.floor(layout.height / metrics.cellHeight)}`
      : "?";
  const rows = [
    row(
      `size cols x rows = ${size}  metrics ${metrics ? `${metrics.cellWidth.toFixed(2)}x${metrics.cellHeight}` : "?"}`,
      GREEN,
    ),
    row("type here; events below"),
    ...log.map((line) => row(line)),
  ];
  while (rows.length < ROWS) rows.push(row(""));
  const frame = {
    columns: COLUMNS,
    rows,
    cursor: { row: Math.min(log.length + 2, ROWS - 1), col: 0 },
  };
  return (
    <View style={{ flex: 1, backgroundColor: "#1e1e1e", padding: 16 }}>
      <Pressable
        onPress={focus}
        onLayout={(e) => setLayout(e.nativeEvent.layout)}
        style={{ width: 600, height: 240 }}
      >
        <PaseoTerminalView
          frame={frame}
          theme={THEME}
          fontFamily="Menlo"
          fontSize={14}
          onCellMetrics={setMetrics}
          style={{ width: 600, height: 240 }}
        />
      </Pressable>
      <PaseoTerminalInputView
        ref={inputRef}
        onTerminalInput={(data) => push(`in ${JSON.stringify(data)}`)}
        onTerminalKey={(e) =>
          push(
            `key ${e.key}${e.ctrl ? " ctrl" : ""}${e.shift ? " shift" : ""}${e.alt ? " alt" : ""}`,
          )
        }
        onFocusChange={(focused) => push(`focus ${focused}`)}
        style={{ position: "absolute", top: 0, left: 0, width: 1, height: 1 }}
      />
    </View>
  );
}

AppRegistry.registerComponent("Paseo", () => InputFixture);
