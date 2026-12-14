import { useCallback, useMemo, type ComponentProps } from "react";
import type { StyleProp, ViewStyle } from "react-native";

import PaseoTerminalNative from "../../gpui/paseo-terminal/src/PaseoTerminalNativeComponent";
import type {
  PaseoTerminalCellMetrics,
  PaseoTerminalFrame,
  PaseoTerminalTheme,
  PaseoTerminalWheel,
} from "./contract";
import { encodeTerminalFrame } from "./frame-encoding";

export * from "./contract";

type NativeStyle = ComponentProps<typeof PaseoTerminalNative>["style"];

export interface PaseoTerminalViewProps {
  frame: PaseoTerminalFrame;
  theme: PaseoTerminalTheme;
  fontFamily: string;
  /** Font size in points after the system font scale is applied. */
  fontSize: number;
  onCellMetrics?: (metrics: PaseoTerminalCellMetrics) => void;
  onWheel?: (wheel: PaseoTerminalWheel) => void;
  style?: StyleProp<ViewStyle>;
}

export function PaseoTerminalView({
  frame,
  onCellMetrics,
  onWheel,
  style,
  ...props
}: PaseoTerminalViewProps) {
  // The generated props read a missing cursor or selection as row 0, so mark them absent with -1.
  const nativeFrame = useMemo(() => {
    const encoded = encodeTerminalFrame(frame);
    return {
      ...encoded,
      cursor: encoded.cursor ?? { row: -1, col: -1 },
      imeCursor: frame.imeCursor ?? { row: -1, col: -1 },
      selection: encoded.selection ?? { startRow: -1, startCol: -1, endRow: -1, endCol: -1 },
    };
  }, [frame]);
  const handleCellMetrics = useCallback(
    (event: { nativeEvent: PaseoTerminalCellMetrics }) => onCellMetrics?.(event.nativeEvent),
    [onCellMetrics],
  );
  const handleWheel = useCallback(
    (event: { nativeEvent: PaseoTerminalWheel }) => onWheel?.(event.nativeEvent),
    [onWheel],
  );
  return (
    <PaseoTerminalNative
      {...props}
      // The codegen style type is narrower than ViewStyle, which the shared props expose.
      style={style as NativeStyle}
      frame={nativeFrame}
      onCellMetrics={handleCellMetrics}
      onTerminalWheel={onWheel ? handleWheel : undefined}
    />
  );
}
