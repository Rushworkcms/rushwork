import { Devices } from "@/components/studio/devices";
import { readDevices } from "@/lib/api-server";

export const metadata = { title: "Devices" };

export default async function DevicesPage() {
  return <Devices devices={await readDevices()} />;
}
