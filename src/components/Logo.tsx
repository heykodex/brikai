import mark from './brik-logo.png'

/** The supplied artwork, cropped only. `screen` drops its black field onto dark surfaces. */
export default function Logo({ className = 'size-7' }: { className?: string }) {
  return <img src={mark} alt="" width={340} height={340} className={`mix-blend-screen ${className}`} />
}
