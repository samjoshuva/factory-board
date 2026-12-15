import { Monitor, Moon, Sun } from "lucide-react";
import { SegmentedControl } from "@/components/ui/segmented";
import { SettingsGroup, SettingsSection } from "@/components/settings/SettingsSection";
import { useDensity, type Density } from "@/lib/prefs";
import { useTheme, type ThemeChoice } from "@/lib/theme";

export function Appearance() {
  const theme = useTheme();
  const [density, setDensity] = useDensity();
  return (
    <SettingsSection title="Appearance" intro="How the board looks on this computer.">
      <SettingsGroup title="Theme" id="look-theme">
        <div>
          <SegmentedControl<ThemeChoice>
            label="Theme"
            value={theme.choice}
            onChange={theme.setChoice}
            options={[
              { value: "light", label: "Light", icon: <Sun className="size-3.5" /> },
              { value: "dark", label: "Dark", icon: <Moon className="size-3.5" /> },
              { value: "system", label: "System", icon: <Monitor className="size-3.5" /> },
            ]}
          />
        </div>
      </SettingsGroup>
      <SettingsGroup title="Density" id="look-density">
        <div>
          <SegmentedControl<Density>
            label="Density"
            value={density}
            onChange={setDensity}
            options={[
              { value: "comfortable", label: "Comfortable" },
              { value: "compact", label: "Compact" },
            ]}
          />
        </div>
        <p className="text-sm text-muted-foreground">Compact fits more cards on the Board.</p>
      </SettingsGroup>
    </SettingsSection>
  );
}
