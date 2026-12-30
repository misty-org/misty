import { useState } from "react";
import { Linking, Modal, Pressable, ScrollView, StyleSheet, Text, View } from "react-native";

export interface MobileRemoteBrowserTab {
  tabId: string;
  deviceId: string;
  deviceName: string;
  title: string;
  url: string;
}

export function RemoteBrowserTabsSheet({
  visible,
  tabs,
  onClose,
}: {
  visible: boolean;
  tabs: MobileRemoteBrowserTab[];
  onClose(): void;
}) {
  const [confirming, setConfirming] = useState<MobileRemoteBrowserTab | null>(null);

  const openOnPhone = async (tab: MobileRemoteBrowserTab) => {
    setConfirming(null);
    if (/^https?:\/\//i.test(tab.url)) {
      await Linking.openURL(tab.url).catch(() => undefined);
    }
    onClose();
  };

  return (
    <Modal visible={visible} animationType="slide" presentationStyle="pageSheet" onRequestClose={onClose}>
      <View style={styles.root}>
        <View style={styles.header}>
          <Text style={styles.title}>Browser tabs on your computers</Text>
          <Pressable onPress={onClose} style={styles.closeBtn}>
            <Text style={styles.closeText}>Done</Text>
          </Pressable>
        </View>
        <ScrollView contentContainerStyle={styles.list}>
          {tabs.length === 0 ? (
            <Text style={styles.empty}>
              No open non-private browser tabs were reported by your online computers.
            </Text>
          ) : (
            tabs.map((tab) => (
              <View key={`${tab.deviceId}:${tab.tabId}`} style={styles.row}>
                <View style={styles.meta}>
                  <Text style={styles.tabTitle} numberOfLines={1}>
                    {tab.title}
                  </Text>
                  <Text style={styles.tabSub} numberOfLines={1}>
                    {tab.deviceName} · {tab.url}
                  </Text>
                </View>
                <Pressable
                  style={styles.continueBtn}
                  onPress={() => setConfirming(tab)}
                >
                  <Text style={styles.continueText}>Continue on phone</Text>
                </Pressable>
              </View>
            ))
          )}
        </ScrollView>
        {confirming ? (
          <View style={styles.confirmBox}>
            <Text style={styles.confirmTitle}>Continue on phone?</Text>
            <Text style={styles.confirmBody}>
              This opens {confirming.title} in your phone browser. Unsaved form data on{" "}
              {confirming.deviceName} won’t carry over.
            </Text>
            <View style={styles.confirmActions}>
              <Pressable onPress={() => setConfirming(null)} style={styles.cancelBtn}>
                <Text style={styles.cancelText}>Cancel</Text>
              </Pressable>
              <Pressable
                onPress={() => void openOnPhone(confirming)}
                style={styles.continueBtn}
              >
                <Text style={styles.continueText}>Open on phone</Text>
              </Pressable>
            </View>
          </View>
        ) : null}
      </View>
    </Modal>
  );
}

const styles = StyleSheet.create({
  root: { flex: 1, backgroundColor: "#111214", padding: 16 },
  header: { flexDirection: "row", alignItems: "center", justifyContent: "space-between", marginBottom: 12 },
  title: { color: "#f5f5f7", fontSize: 17, fontWeight: "600" },
  closeBtn: { paddingHorizontal: 10, paddingVertical: 6 },
  closeText: { color: "#6ea8fe", fontSize: 15, fontWeight: "500" },
  list: { gap: 10, paddingBottom: 24 },
  empty: { color: "#9ba1a6", fontSize: 14, lineHeight: 20 },
  row: {
    flexDirection: "row",
    alignItems: "center",
    justifyContent: "space-between",
    gap: 12,
    padding: 12,
    borderRadius: 10,
    backgroundColor: "#1b1d21",
  },
  meta: { flex: 1, gap: 2 },
  tabTitle: { color: "#f5f5f7", fontSize: 15, fontWeight: "500" },
  tabSub: { color: "#9ba1a6", fontSize: 12 },
  continueBtn: { backgroundColor: "#2563eb", paddingHorizontal: 12, paddingVertical: 8, borderRadius: 8 },
  continueText: { color: "#ffffff", fontSize: 13, fontWeight: "600" },
  confirmBox: { backgroundColor: "#1f2228", padding: 14, borderRadius: 12, gap: 8 },
  confirmTitle: { color: "#f5f5f7", fontSize: 15, fontWeight: "600" },
  confirmBody: { color: "#c2c7cf", fontSize: 13, lineHeight: 18 },
  confirmActions: { flexDirection: "row", justifyContent: "flex-end", gap: 10, marginTop: 4 },
  cancelBtn: { paddingHorizontal: 12, paddingVertical: 8 },
  cancelText: { color: "#9ba1a6", fontSize: 13, fontWeight: "500" },
});
