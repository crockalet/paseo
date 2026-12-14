import { codegenNativeComponent, type CodegenTypes, type ViewProps } from "react-native";

interface CursorProp {
  row: CodegenTypes.Int32;
  col: CodegenTypes.Int32;
}

interface SelectionProp {
  startRow: CodegenTypes.Int32;
  startCol: CodegenTypes.Int32;
  endRow: CodegenTypes.Int32;
  endCol: CodegenTypes.Int32;
}

interface FrameProp {
  columns: CodegenTypes.Int32;
  rows: readonly string[];
  cursor?: CursorProp;
  imeCursor?: CursorProp;
  selection?: SelectionProp;
}

interface ThemeProp {
  background: CodegenTypes.Double;
  cursor: CodegenTypes.Double;
  selectionBackground: CodegenTypes.Double;
}

interface CellMetricsEvent {
  cellWidth: CodegenTypes.Float;
  cellHeight: CodegenTypes.Float;
}

interface WheelEvent {
  // DOM convention: positive deltaY scrolls toward newer output.
  deltaX: CodegenTypes.Float;
  deltaY: CodegenTypes.Float;
  // 0 = pixels, 1 = lines.
  deltaMode: CodegenTypes.Int32;
  x: CodegenTypes.Float;
  y: CodegenTypes.Float;
  shift: boolean;
  alt: boolean;
  ctrl: boolean;
}

interface NativeProps extends ViewProps {
  frame: FrameProp;
  theme: ThemeProp;
  fontFamily: string;
  fontSize: CodegenTypes.Float;
  onCellMetrics?: CodegenTypes.DirectEventHandler<CellMetricsEvent>;
  onTerminalWheel?: CodegenTypes.DirectEventHandler<WheelEvent>;
}

export default codegenNativeComponent<NativeProps>("PaseoTerminal", { interfaceOnly: true });
