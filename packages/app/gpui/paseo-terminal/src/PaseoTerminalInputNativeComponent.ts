import {
  codegenNativeCommands,
  codegenNativeComponent,
  type CodegenTypes,
  type ViewProps,
} from "react-native";

interface InputEvent {
  data: string;
}

interface KeyEvent {
  key: string;
  ctrl: boolean;
  shift: boolean;
  alt: boolean;
  meta: boolean;
}

interface PasteEvent {
  text: string;
}

interface CopyEvent {
  requested: boolean;
}

interface FocusEvent {
  focused: boolean;
}

interface NativeProps extends ViewProps {
  onTerminalInput?: CodegenTypes.DirectEventHandler<InputEvent>;
  onTerminalKey?: CodegenTypes.DirectEventHandler<KeyEvent>;
  onTerminalPaste?: CodegenTypes.DirectEventHandler<PasteEvent>;
  onTerminalCopy?: CodegenTypes.DirectEventHandler<CopyEvent>;
  onFocusChange?: CodegenTypes.DirectEventHandler<FocusEvent>;
}

export interface PaseoTerminalInputCommands {
  focusInput: (ref: React.ComponentRef<typeof PaseoTerminalInput>) => void;
  blurInput: (ref: React.ComponentRef<typeof PaseoTerminalInput>) => void;
}

export const Commands = codegenNativeCommands<PaseoTerminalInputCommands>({
  supportedCommands: ["focusInput", "blurInput"],
});

// The codegen reads this declaration for the command ref type, as in its kitchen-sink spec.
// oxlint-disable-next-line typescript-eslint/no-explicit-any
const PaseoTerminalInput: any = null;

export default codegenNativeComponent<NativeProps>("PaseoTerminalInput", {
  interfaceOnly: true,
});
