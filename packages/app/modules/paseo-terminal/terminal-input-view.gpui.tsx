import { forwardRef, useCallback, useImperativeHandle, useRef } from "react";
import type { ComponentProps, ComponentRef } from "react";
import type {
  PaseoTerminalInputKeyEvent,
  PaseoTerminalInputViewHandle,
  PaseoTerminalInputViewProps,
} from "./terminal-input-view";
import PaseoTerminalInputNative, {
  Commands,
} from "../../gpui/paseo-terminal/src/PaseoTerminalInputNativeComponent";

export type {
  PaseoTerminalInputKeyEvent,
  PaseoTerminalInputViewHandle,
  PaseoTerminalInputViewProps,
};

type NativeStyle = ComponentProps<typeof PaseoTerminalInputNative>["style"];

export const PaseoTerminalInputView = forwardRef<
  PaseoTerminalInputViewHandle,
  PaseoTerminalInputViewProps
>(function PaseoTerminalInputView(
  {
    onTerminalInput,
    onTerminalKey,
    onTerminalPaste,
    onTerminalCopy,
    onFocusChange,
    style,
    ...props
  },
  ref,
) {
  const nativeRef = useRef<ComponentRef<typeof PaseoTerminalInputNative>>(null);
  useImperativeHandle(
    ref,
    () => ({
      focusInput: async () => {
        if (nativeRef.current) Commands.focusInput(nativeRef.current);
      },
      showKeyboard: async () => {
        if (nativeRef.current) Commands.focusInput(nativeRef.current);
      },
      blurInput: async () => {
        if (nativeRef.current) Commands.blurInput(nativeRef.current);
      },
    }),
    [],
  );
  const handleInput = useCallback(
    (event: { nativeEvent: { data: string } }) => onTerminalInput?.(event.nativeEvent.data),
    [onTerminalInput],
  );
  const handleKey = useCallback(
    (event: { nativeEvent: PaseoTerminalInputKeyEvent }) => onTerminalKey?.(event.nativeEvent),
    [onTerminalKey],
  );
  const handlePaste = useCallback(
    (event: { nativeEvent: { text: string } }) => onTerminalPaste?.(event.nativeEvent.text),
    [onTerminalPaste],
  );
  const handleCopy = useCallback(() => onTerminalCopy?.(), [onTerminalCopy]);
  const handleFocus = useCallback(
    (event: { nativeEvent: { focused: boolean } }) => onFocusChange?.(event.nativeEvent.focused),
    [onFocusChange],
  );
  return (
    <PaseoTerminalInputNative
      // ViewProps accessibility handlers type their event target more narrowly than codegen does.
      {...(props as ComponentProps<typeof PaseoTerminalInputNative>)}
      // The codegen component types its ref as a number or element; commands take the element.
      ref={nativeRef as never}
      // The codegen style type is narrower than ViewStyle, which the shared props expose.
      style={style as NativeStyle}
      onTerminalInput={handleInput}
      onTerminalKey={handleKey}
      onTerminalPaste={handlePaste}
      onTerminalCopy={handleCopy}
      onFocusChange={handleFocus}
    />
  );
});
