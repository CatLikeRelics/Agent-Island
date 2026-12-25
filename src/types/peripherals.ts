export type BatteryStyle = 'ring' | 'percentage' | 'segmented'
export type BatteryStatus = 'online' | 'sleeping' | 'offline' | 'timeout' | 'unsupported' | 'unknown'

export interface PeripheralDisplay {
  enabled: boolean
  monitorId: string | null
  gap: number
  style: BatteryStyle
  color: string
}

export interface PeripheralDevice {
  id: string
  model: string
  connection: string
  receiver: string
  supported: boolean
  status: BatteryStatus
  batteryHint?: string | null
  stale?: boolean
  percent: number | null
  charging: boolean | null
  sampledAt: string | null
}

export interface PeripheralDeviceOptions {
  name: string | null
  visible: boolean
  color: string | null
  model: string
  connection: string
  supported: boolean
}

export interface PeripheralMonitor { id: string; name: string; primary: boolean }

export interface PeripheralSnapshot {
  devices: PeripheralDevice[]
  monitors: PeripheralMonitor[]
  activeMonitorId: string | null
  taskbarStatus: string
}

export interface PeripheralState {
  theme: string
  preferences: { display: PeripheralDisplay; devices: Record<string, PeripheralDeviceOptions> }
  snapshot: PeripheralSnapshot
  error: string | null
}
