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

interface NativeProps extends ViewProps {
  frame: FrameProp;
  theme: ThemeProp;
  fontFamily: string;
  fontSize: CodegenTypes.Float;
  onCellMetrics?: CodegenTypes.DirectEventHandler<CellMetricsEvent>;
}

export default codegenNativeComponent<NativeProps>("PaseoTerminal", { interfaceOnly: true });
