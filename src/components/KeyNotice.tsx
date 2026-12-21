/** Shown wherever the key is entered or managed, so the person always knows where it lives. */
export default function KeyNotice() {
  return (
    <div className="border-l-2 border-paper pl-4 text-sm leading-relaxed text-neutral-300">
      <p className="font-semibold text-paper">Your key is saved inside your computer.</p>
      <p className="mt-2">
        Brik AI keeps your API key in your computer's secure store: Windows Credential Manager, the macOS Keychain or your Linux desktop's keyring.
        If that isn't available, it uses a private file in its own data folder and tells you in Settings. It is not stored in any cloud storage and it never goes to Brik.
        It is sent only to Google, together with your messages, when you chat.
      </p>
      <p className="mt-2">
        If you find anything out of place, such as usage you don't recognise, reset the key. Remove it from Brik AI in Settings, then delete or regenerate it in Google AI Studio.
      </p>
    </div>
  )
}
